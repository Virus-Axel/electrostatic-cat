use std::env;
use std::io::{self, BufWriter, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
const FRAME_RATE: u32 = 30;
const POINTS_PER_FRAME: usize = 80_000;
const FRAME_DURATION: Duration = Duration::from_nanos(1_000_000_000 / FRAME_RATE as u64);
const TRANSFORMS: [Transform; 4] = [
    Transform {
        affine: [
            [0.50, -0.20, 0.12, -0.52],
            [0.20, 0.50, 0.05, -0.15],
            [-0.08, 0.12, 0.48, -0.34],
        ],
        variation: Variation::Swirl,
        linear_weight: 0.72,
        color: [0.10, 0.72, 1.00],
    },
    Transform {
        affine: [
            [0.50, 0.20, -0.12, 0.52],
            [-0.20, 0.50, 0.05, -0.15],
            [0.08, 0.12, 0.48, 0.34],
        ],
        variation: Variation::Spherical,
        linear_weight: 0.76,
        color: [1.00, 0.27, 0.18],
    },
    Transform {
        affine: [
            [0.46, -0.08, 0.08, 0.00],
            [0.10, 0.45, -0.15, 0.50],
            [-0.12, 0.18, 0.42, 0.05],
        ],
        variation: Variation::Sinusoidal,
        linear_weight: 0.66,
        color: [0.44, 0.22, 1.00],
    },
    Transform {
        affine: [
            [0.40, 0.08, -0.10, 0.00],
            [-0.08, 0.40, 0.12, -0.48],
            [0.14, -0.10, 0.35, 0.00],
        ],
        variation: Variation::Swirl,
        linear_weight: 0.62,
        color: [1.00, 0.76, 0.24],
    },
];

#[derive(Clone, Copy)]
enum Variation {
    Swirl,
    Spherical,
    Sinusoidal,
}

struct Transform {
    affine: [[f32; 4]; 3],
    variation: Variation,
    linear_weight: f32,
    color: [f32; 3],
}

struct FlameRenderer {
    orbit: [f32; 3],
    color: [f32; 3],
    rng: u32,
    density: Vec<[f32; 4]>,
}

impl FlameRenderer {
    fn new() -> Self {
        Self {
            orbit: [0.13, -0.08, 0.04],
            color: [0.4, 0.6, 1.0],
            rng: 0xA341_316C,
            density: vec![[0.0; 4]; WIDTH * HEIGHT],
        }
    }

    fn render(&mut self, frame: &mut [u8], frame_number: u32) {
        for pixel in &mut self.density {
            for channel in pixel {
                *channel *= 0.94;
            }
        }

        let angle = frame_number as f32 * 0.0018;
        let (sin_yaw, cos_yaw) = angle.sin_cos();
        let (sin_pitch, cos_pitch) = 0.28f32.sin_cos();

        for _ in 0..POINTS_PER_FRAME {
            let choice = self.next_random() % 100;
            let transform_index = match choice {
                0..=33 => 0,
                34..=67 => 1,
                68..=85 => 2,
                _ => 3,
            };
            let transform = &TRANSFORMS[transform_index];
            let [x, y, z] = self.orbit;
            let affine = &transform.affine;
            let q = [
                affine[0][0] * x + affine[0][1] * y + affine[0][2] * z + affine[0][3],
                affine[1][0] * x + affine[1][1] * y + affine[1][2] * z + affine[1][3],
                affine[2][0] * x + affine[2][1] * y + affine[2][2] * z + affine[2][3],
            ];
            let varied = match transform.variation {
                Variation::Swirl => {
                    let radius_squared = q[0] * q[0] + q[1] * q[1];
                    let (sin, cos) = radius_squared.sin_cos();
                    [q[0] * sin - q[1] * cos, q[0] * cos + q[1] * sin, q[2]]
                }
                Variation::Spherical => {
                    let inverse_radius = 1.0 / (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + 0.35);
                    [
                        q[0] * inverse_radius,
                        q[1] * inverse_radius,
                        q[2] * inverse_radius,
                    ]
                }
                Variation::Sinusoidal => [q[0].sin(), q[1].sin(), q[2].sin()],
            };
            let nonlinear_weight = 1.0 - transform.linear_weight;
            self.orbit = [
                transform.linear_weight * q[0] + nonlinear_weight * varied[0],
                transform.linear_weight * q[1] + nonlinear_weight * varied[1],
                transform.linear_weight * q[2] + nonlinear_weight * varied[2],
            ];
            for (channel, target) in self.color.iter_mut().zip(transform.color) {
                *channel = *channel * 0.82 + target * 0.18;
            }

            let [x, y, z] = self.orbit;
            let rotated_x = x * cos_yaw + z * sin_yaw;
            let rotated_z = -x * sin_yaw + z * cos_yaw;
            let rotated_y = y * cos_pitch - rotated_z * sin_pitch;
            let depth = y * sin_pitch + rotated_z * cos_pitch;
            let perspective = 780.0 / (3.2 - depth);
            let screen_x = (WIDTH as f32 * 0.5 + rotated_x * perspective) as isize;
            let screen_y = (HEIGHT as f32 * 0.5 - rotated_y * perspective) as isize;
            self.accumulate(screen_x, screen_y);
        }

        for (index, pixel) in self.density.iter().enumerate() {
            let amount = pixel[3];
            let brightness = (amount / (amount + 0.28)).sqrt();
            let offset = index * 3;
            if amount > 0.0001 {
                frame[offset] = (pixel[0] / amount * brightness * 255.0).min(255.0) as u8;
                frame[offset + 1] = (pixel[1] / amount * brightness * 255.0).min(255.0) as u8;
                frame[offset + 2] = (pixel[2] / amount * brightness * 255.0).min(255.0) as u8;
            } else {
                frame[offset..offset + 3].fill(0);
            }
        }
    }

    fn accumulate(&mut self, x: isize, y: isize) {
        if x < 0 || y < 0 || x >= WIDTH as isize - 1 || y >= HEIGHT as isize - 1 {
            return;
        }

        let index = y as usize * WIDTH + x as usize;
        let color = self.color;
        for (offset, weight) in [
            (0, 0.5625),
            (1, 0.1875),
            (WIDTH, 0.1875),
            (WIDTH + 1, 0.0625),
        ] {
            let pixel = &mut self.density[index + offset];
            pixel[0] += color[0] * weight;
            pixel[1] += color[1] * weight;
            pixel[2] += color[2] * weight;
            pixel[3] += weight;
        }
    }

    fn next_random(&mut self) -> u32 {
        let mut value = self.rng;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        self.rng = value;
        value
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let Some(destination) = args.next() else {
        return Err("usage: electrostatic-cat <rtmp[s]://destination/stream-key>".into());
    };
    if args.next().is_some() {
        return Err("expected exactly one RTMP destination URL".into());
    }
    if !(destination.starts_with("rtmp://") || destination.starts_with("rtmps://")) {
        return Err("destination must use the rtmp:// or rtmps:// scheme".into());
    }

    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "warning",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-video_size",
            &format!("{WIDTH}x{HEIGHT}"),
            "-framerate",
            &FRAME_RATE.to_string(),
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-tune",
            "zerolatency",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "flv",
            &destination,
        ])
        .stdin(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;

    let result = send_video(&mut ffmpeg);
    if let Err(error) = result {
        let status = ffmpeg.wait()?;
        if !status.success() {
            return Err(format!("ffmpeg exited with {status}: {error}").into());
        }
        return Err(error.into());
    }
    Ok(())
}

fn send_video(ffmpeg: &mut Child) -> io::Result<()> {
    let stdin = ffmpeg
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("could not open ffmpeg input"))?;
    let mut input = BufWriter::new(stdin);
    let mut frame_number = 0u32;
    let mut frame = vec![0; WIDTH * HEIGHT * 3];
    let mut renderer = FlameRenderer::new();

    loop {
        let frame_start = Instant::now();
        renderer.render(&mut frame, frame_number);
        input.write_all(&frame)?;
        input.flush()?;
        frame_number = frame_number.wrapping_add(1);

        if let Some(status) = ffmpeg.try_wait()? {
            return Err(io::Error::other(format!(
                "ffmpeg exited before the stream ended with {status}"
            )));
        }

        thread::sleep(FRAME_DURATION.saturating_sub(frame_start.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_colored_flame_and_rotates_the_view() {
        let mut renderer = FlameRenderer::new();
        let mut first = vec![0; WIDTH * HEIGHT * 3];
        let mut next = vec![0; WIDTH * HEIGHT * 3];
        renderer.render(&mut first, 0);
        renderer.render(&mut next, 30);

        assert_eq!(first.len(), WIDTH * HEIGHT * 3);
        assert_ne!(first, next);
        assert!(first.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]));
        assert!(first.chunks_exact(3).any(|pixel| pixel[0] != pixel[2]));
    }
}
