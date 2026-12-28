use std::env;
use std::io::{self, BufWriter, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
const FRAME_RATE: u32 = 30;
const POINTS_PER_FRAME: usize = 140_000;
const TAU: f32 = std::f32::consts::TAU;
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

impl Variation {
    fn next(self) -> Self {
        match self {
            Self::Swirl => Self::Spherical,
            Self::Spherical => Self::Sinusoidal,
            Self::Sinusoidal => Self::Swirl,
        }
    }
}

struct Transform {
    affine: [[f32; 4]; 3],
    variation: Variation,
    linear_weight: f32,
    color: [f32; 3],
}

struct Camera {
    position: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    forward: [f32; 3],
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
                *channel *= 0.985;
            }
        }

        let time = frame_number as f32 / FRAME_RATE as f32;
        let camera = camera_at(time);

        for _ in 0..POINTS_PER_FRAME {
            let choice = self.next_random() % 100;
            let transform_index = match choice {
                0..=33 => 0,
                34..=67 => 1,
                68..=85 => 2,
                _ => 3,
            };
            let transform = &TRANSFORMS[transform_index];
            let phase =
                time * (0.13 + transform_index as f32 * 0.017) + transform_index as f32 * 1.71;
            let (sin_phase, cos_phase) = phase.sin_cos();
            let [x, y, z] = self.orbit;
            let affine = &transform.affine;
            let mut q = [
                affine[0][0] * x + affine[0][1] * y + affine[0][2] * z + affine[0][3],
                affine[1][0] * x + affine[1][1] * y + affine[1][2] * z + affine[1][3],
                affine[2][0] * x + affine[2][1] * y + affine[2][2] * z + affine[2][3],
            ];
            let scale = 1.0 + 0.09 * (phase * 0.73).sin();
            let turn = 0.11 * sin_phase;
            let (sin_turn, cos_turn) = turn.sin_cos();
            let rotated_x = (q[0] * cos_turn - q[1] * sin_turn) * scale;
            let rotated_y = (q[0] * sin_turn + q[1] * cos_turn) * scale;
            q = [
                rotated_x + 0.10 * (phase * 0.61).sin(),
                rotated_y + 0.10 * (phase * 0.53 + 1.0).sin(),
                q[2] * (1.0 + 0.12 * cos_phase) + 0.08 * (phase * 0.47).sin(),
            ];

            let morph = 0.5 - 0.5 * (TAU * time / 28.0 + transform_index as f32 * 1.37).cos();
            let from = apply_variation(transform.variation, q, phase);
            let to = apply_variation(transform.variation.next(), q, phase + 0.8);
            let varied = [
                from[0] * (1.0 - morph) + to[0] * morph,
                from[1] * (1.0 - morph) + to[1] * morph,
                from[2] * (1.0 - morph) + to[2] * morph,
            ];
            let linear_weight =
                (transform.linear_weight + 0.08 * (phase * 0.41).sin()).clamp(0.45, 0.85);
            let nonlinear_weight = 1.0 - linear_weight;
            self.orbit = [
                linear_weight * q[0] + nonlinear_weight * varied[0],
                linear_weight * q[1] + nonlinear_weight * varied[1],
                linear_weight * q[2] + nonlinear_weight * varied[2],
            ];
            for (index, (channel, target)) in self.color.iter_mut().zip(transform.color).enumerate()
            {
                let palette_wave = 0.82 + 0.18 * (time * 0.19 + index as f32 * 2.1).sin();
                *channel = *channel * 0.82 + target * palette_wave * 0.18;
            }

            let relative = subtract(self.orbit, camera.position);
            let depth = dot(relative, camera.forward);
            if depth <= 0.24 {
                continue;
            }
            let perspective = WIDTH as f32 * 0.46 / depth;
            let screen_x =
                (WIDTH as f32 * 0.5 + dot(relative, camera.right) * perspective) as isize;
            let screen_y = (HEIGHT as f32 * 0.5 - dot(relative, camera.up) * perspective) as isize;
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

fn camera_at(time: f32) -> Camera {
    let position = [
        0.4 * (time * 0.17).sin(),
        0.27 * (time * 0.13 + 1.2).sin(),
        0.4 * (time * 0.15).cos(),
    ];
    let yaw = (-position[0]).atan2(-position[2]) + time * 0.08 + 0.3 * (time * 0.09).sin();
    let horizontal_distance = (position[0] * position[0] + position[2] * position[2]).sqrt();
    let pitch = (-position[1]).atan2(horizontal_distance) + 0.17 * (time * 0.19 + 0.6).sin();
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let forward = [sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch];
    let right = [cos_yaw, 0.0, -sin_yaw];
    let up = cross(forward, right);
    let roll = 0.78 * (time * 0.23).sin();
    let (sin_roll, cos_roll) = roll.sin_cos();

    Camera {
        position,
        right: add(scale(right, cos_roll), scale(up, sin_roll)),
        up: subtract(scale(up, cos_roll), scale(right, sin_roll)),
        forward,
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(vector: [f32; 3], amount: f32) -> [f32; 3] {
    [vector[0] * amount, vector[1] * amount, vector[2] * amount]
}

fn apply_variation(variation: Variation, point: [f32; 3], phase: f32) -> [f32; 3] {
    let [x, y, z] = point;
    match variation {
        Variation::Swirl => {
            let radius_squared = x * x + y * y;
            let twist = radius_squared * (1.0 + 0.22 * phase.sin());
            let (sin, cos) = twist.sin_cos();
            [x * sin - y * cos, x * cos + y * sin, z]
        }
        Variation::Spherical => {
            let radius = x * x + y * y + z * z;
            let inverse_radius = 1.0 / (radius + 0.35 + 0.08 * phase.cos());
            [x * inverse_radius, y * inverse_radius, z * inverse_radius]
        }
        Variation::Sinusoidal => {
            let frequency = 1.0 + 0.22 * phase.cos();
            [
                (x * frequency + 0.2 * phase.sin()).sin(),
                (y * frequency + 0.2 * phase.cos()).sin(),
                (z * frequency + 0.2 * phase.sin()).sin(),
            ]
        }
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

    #[test]
    fn nonlinear_variations_evolve_without_unbounded_values() {
        let point = [0.3, -0.2, 0.4];
        for variation in [
            Variation::Swirl,
            Variation::Spherical,
            Variation::Sinusoidal,
        ] {
            let initial = apply_variation(variation, point, 0.0);
            let evolved = apply_variation(variation, point, 1.7);
            assert_ne!(initial, evolved);
            assert!(evolved.into_iter().all(f32::is_finite));
        }
    }

    #[test]
    fn camera_moves_inside_the_flame_and_keeps_a_valid_view_basis() {
        let first = camera_at(0.0);
        let later = camera_at(12.0);

        assert_ne!(first.position, later.position);
        assert_ne!(first.forward, later.forward);
        assert!(first.position.into_iter().all(|axis| axis.abs() < 0.7));
        for camera in [first, later] {
            assert!((dot(camera.forward, camera.forward) - 1.0).abs() < 0.001);
            assert!((dot(camera.right, camera.right) - 1.0).abs() < 0.001);
            assert!((dot(camera.up, camera.up) - 1.0).abs() < 0.001);
            assert!(dot(camera.forward, camera.right).abs() < 0.001);
            assert!(dot(camera.forward, camera.up).abs() < 0.001);
        }
    }

    #[test]
    fn flythrough_keeps_visible_flame_on_screen() {
        let mut renderer = FlameRenderer::new();
        let mut frame = vec![0; WIDTH * HEIGHT * 3];
        for frame_number in (0..120).step_by(10) {
            renderer.render(&mut frame, frame_number);
            let lit_pixels = frame
                .chunks_exact(3)
                .filter(|pixel| **pixel != [0, 0, 0])
                .count();
            assert!(
                lit_pixels > 500,
                "frame {frame_number} only had {lit_pixels} lit pixels"
            );
        }
    }
}
