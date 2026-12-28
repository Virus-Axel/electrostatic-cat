use std::env;
use std::io::{self, BufWriter, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

mod gpu;

use gpu::GpuRenderer;

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
const FRAME_RATE: u32 = 30;
const POINTS_PER_FRAME: usize = 140_000;
const LOW_WIDTH: usize = 640;
const LOW_HEIGHT: usize = 360;
const LOW_POINTS_PER_FRAME: usize = 35_000;
const TAU: f32 = std::f32::consts::TAU;
const VISUAL_VARIATION: &str = "mod(floor(t/24),9)";
const VARIATION_ROOT: &str = "if(eq({VISUAL_VARIATION},0),0,if(eq({VISUAL_VARIATION},1),3,if(eq({VISUAL_VARIATION},2),5,if(eq({VISUAL_VARIATION},3),7,if(eq({VISUAL_VARIATION},4),2,if(eq({VISUAL_VARIATION},5),10,if(eq({VISUAL_VARIATION},6),4,if(eq({VISUAL_VARIATION},7),9,1))))))))";
const MELODY_STEP: &str = "mod(floor(t*2)+{VISUAL_VARIATION},8)";
const MELODY_INTERVAL: &str = "if(eq({MELODY_STEP},0),0,if(eq({MELODY_STEP},1),3,if(eq({MELODY_STEP},2),7,if(eq({MELODY_STEP},3),10,if(eq({MELODY_STEP},4),12,if(eq({MELODY_STEP},5),10,if(eq({MELODY_STEP},6),7,3)))))))";
const NOTE_SEMITONES: &str = "(({VARIATION_ROOT})+({MELODY_INTERVAL}))";
const KICK_SHAPE: &str = "(sin(2*PI*(48*t-2*mod(t*2,1)^2))*exp(-mod(t*2,1)*8))";
const CLAP_SHAPE: &str = "((sin(2*PI*1800*t)+0.5*sin(2*PI*2700*t))*exp(-mod(t*2,1)*14))";
const HAT_SHAPE: &str =
    "((sin(2*PI*7900*t)+0.6*sin(2*PI*10300*t)+0.4*sin(2*PI*12700*t))*exp(-mod(t*4,1)*24))";
const AUDIO_FILTER: &str =
    "acompressor=threshold=0.08:ratio=3:attack=15:release=250:makeup=2,aecho=0.8:0.88:420|710:0.30|0.20,loudnorm=I=-14:TP=-1.0:LRA=7,alimiter=limit=0.891:level=false";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RenderConfig {
    width: usize,
    height: usize,
    points_per_frame: usize,
}

fn audio_source() -> String {
    let root = VARIATION_ROOT.replace("{VISUAL_VARIATION}", VISUAL_VARIATION);
    let step = MELODY_STEP.replace("{VISUAL_VARIATION}", VISUAL_VARIATION);
    let interval = MELODY_INTERVAL.replace("{MELODY_STEP}", &step);
    let note = NOTE_SEMITONES
        .replace("{VARIATION_ROOT}", &root)
        .replace("{MELODY_INTERVAL}", &interval);
    let kick = format!(
        "0.28*{KICK_SHAPE}+0.11*if(gt(eq(mod({VISUAL_VARIATION},3),1)*eq(mod(floor(t*2),4),2)+eq(mod({VISUAL_VARIATION},3),2)*eq(mod(floor(t*2),4),3),0),{KICK_SHAPE},0)"
    );
    let clap = format!(
        "0.14*if(gt(eq(mod(floor(t*2),4),3)+eq(mod(floor(t*2),4),1)*not(eq(mod({VISUAL_VARIATION},3),1)),0),{CLAP_SHAPE},0)"
    );
    let hat = format!(
        "0.045*if(gt(eq(mod(floor(t*4),2),1)+eq(mod({VISUAL_VARIATION},3),2)*eq(mod(floor(t*4),4),0),0),{HAT_SHAPE},0)"
    );
    format!(
        concat!(
            "aevalsrc=exprs='",
            "{KICK}+{CLAP}+{HAT}+",
            "0.11*sin(2*PI*55*pow(2,({VARIATION_ROOT})/12)*t+0.25*sin(2*PI*0.07*t))+",
            "0.06*sin(2*PI*110*pow(2,({VARIATION_ROOT})/12)*t)+",
            "0.045*sin(2*PI*164.81*pow(2,({VARIATION_ROOT})/12)*t+0.2*sin(2*PI*0.11*t))+",
            "0.13*sin(2*PI*220*pow(2,({NOTE_SEMITONES})/12)*t)*",
            "pow(max(0,sin(PI*mod(t*2,1))),2)+",
            "0.055*sin(2*PI*440*pow(2,({NOTE_SEMITONES})/12)*t)*",
            "pow(max(0,sin(PI*mod(t*2,1))),3)",
            "|",
            "{KICK}+{CLAP}+{HAT}+",
            "0.11*sin(2*PI*55.15*pow(2,({VARIATION_ROOT})/12)*t+0.25*sin(2*PI*0.071*t))+",
            "0.06*sin(2*PI*110.2*pow(2,({VARIATION_ROOT})/12)*t)+",
            "0.045*sin(2*PI*164.9*pow(2,({VARIATION_ROOT})/12)*t+0.2*sin(2*PI*0.109*t))+",
            "0.13*sin(2*PI*220.3*pow(2,({NOTE_SEMITONES})/12)*t+0.1)*",
            "pow(max(0,sin(PI*mod(t*2+0.08,1))),2)+",
            "0.055*sin(2*PI*440.7*pow(2,({NOTE_SEMITONES})/12)*t)*",
            "pow(max(0,sin(PI*mod(t*2+0.08,1))),3)",
            "':s=48000:c=stereo"
        ),
        KICK = kick,
        CLAP = clap,
        HAT = hat,
        VARIATION_ROOT = root,
        NOTE_SEMITONES = note
    )
}

impl RenderConfig {
    const fn high() -> Self {
        Self {
            width: WIDTH,
            height: HEIGHT,
            points_per_frame: POINTS_PER_FRAME,
        }
    }

    const fn low() -> Self {
        Self {
            width: LOW_WIDTH,
            height: LOW_HEIGHT,
            points_per_frame: LOW_POINTS_PER_FRAME,
        }
    }
}

#[derive(Clone, Copy)]
enum Variation {
    Swirl,
    Spherical,
    Sinusoidal,
    Horseshoe,
    Polar,
    Disc,
    Heart,
    Popcorn,
    Julia,
}

const VARIATIONS: [Variation; 9] = [
    Variation::Swirl,
    Variation::Spherical,
    Variation::Sinusoidal,
    Variation::Horseshoe,
    Variation::Polar,
    Variation::Disc,
    Variation::Heart,
    Variation::Popcorn,
    Variation::Julia,
];

impl Variation {
    fn next(self) -> Self {
        Self::at(self.index() + 1)
    }

    fn at(index: usize) -> Self {
        VARIATIONS[index % VARIATIONS.len()]
    }

    fn index(self) -> usize {
        match self {
            Self::Swirl => 0,
            Self::Spherical => 1,
            Self::Sinusoidal => 2,
            Self::Horseshoe => 3,
            Self::Polar => 4,
            Self::Disc => 5,
            Self::Heart => 6,
            Self::Popcorn => 7,
            Self::Julia => 8,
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
    config: RenderConfig,
}

enum RendererMode {
    Auto,
    Cpu,
    Gpu,
}

enum VideoRenderer {
    Cpu(FlameRenderer),
    Gpu(GpuRenderer),
}

impl VideoRenderer {
    fn config(&self) -> RenderConfig {
        match self {
            Self::Cpu(renderer) => renderer.config,
            Self::Gpu(renderer) => renderer.config(),
        }
    }

    fn render(&mut self, frame: &mut [u8], frame_number: u32) -> Result<(), String> {
        match self {
            Self::Cpu(renderer) => {
                renderer.render(frame, frame_number);
                Ok(())
            }
            Self::Gpu(renderer) => renderer.render(frame, frame_number),
        }
    }
}

impl FlameRenderer {
    fn with_config(config: RenderConfig) -> Self {
        Self {
            orbit: [0.13, -0.08, 0.04],
            color: [0.4, 0.6, 1.0],
            rng: 0xA341_316C,
            density: vec![[0.0; 4]; config.width * config.height],
            config,
        }
    }

    fn render(&mut self, frame: &mut [u8], frame_number: u32) {
        self.begin_frame();
        let time = frame_number as f32 / FRAME_RATE as f32;
        let camera = camera_at(time);

        for _ in 0..self.config.points_per_frame {
            let random = self.next_random();
            let choice = random % 100;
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

            let variation_cycle = time / 24.0 + transform_index as f32 * 0.71;
            let variation_step = variation_cycle.floor() as usize;
            let morph = 0.5 - 0.5 * (TAU * variation_cycle.fract()).cos();
            let from_variation = Variation::at(transform.variation.index() + variation_step);
            let from = apply_variation(from_variation, q, phase, random);
            let to = apply_variation(from_variation.next(), q, phase + 0.8, random);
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
            let perspective = self.config.width as f32 * 0.46 / depth;
            let screen_x = (self.config.width as f32 * 0.5
                + dot(relative, camera.right) * perspective) as isize;
            let screen_y =
                (self.config.height as f32 * 0.5 - dot(relative, camera.up) * perspective) as isize;
            self.accumulate(screen_x, screen_y);
        }
        self.finish_frame(frame);
    }

    fn begin_frame(&mut self) {
        for pixel in &mut self.density {
            for channel in pixel {
                *channel *= 0.985;
            }
        }
    }

    fn render_gpu_points(&mut self, frame: &mut [u8], points: &[u8]) {
        self.begin_frame();
        for point in points.as_chunks::<32>().0 {
            let read = |offset| {
                f32::from_le_bytes(
                    point[offset..offset + 4]
                        .try_into()
                        .expect("four-byte float"),
                )
            };
            if read(20) < 0.5 {
                continue;
            }
            self.accumulate_color(
                read(0) as isize,
                read(4) as isize,
                [read(8), read(12), read(16)],
            );
        }
        self.finish_frame(frame);
    }

    fn finish_frame(&self, frame: &mut [u8]) {
        let max_density = self
            .density
            .iter()
            .map(|pixel| pixel[3])
            .fold(0.0f32, f32::max);
        let max_log_density = (1.0 + max_density * 2.0).ln().max(f32::EPSILON);
        for (index, pixel) in self.density.iter().enumerate() {
            let offset = index * 3;
            frame[offset..offset + 3].copy_from_slice(&tone_map_density(*pixel, max_log_density));
        }
    }

    fn accumulate(&mut self, x: isize, y: isize) {
        self.accumulate_color(x, y, self.color);
    }

    fn accumulate_color(&mut self, x: isize, y: isize, color: [f32; 3]) {
        if x < 0
            || y < 0
            || x >= self.config.width as isize - 1
            || y >= self.config.height as isize - 1
        {
            return;
        }

        let index = y as usize * self.config.width + x as usize;
        for (offset, weight) in [
            (0, 0.5625),
            (1, 0.1875),
            (self.config.width, 0.1875),
            (self.config.width + 1, 0.0625),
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

fn tone_map_density(pixel: [f32; 4], max_log_density: f32) -> [u8; 3] {
    let amount = pixel[3];
    if amount <= 0.0001 {
        return [0; 3];
    }

    let log_density = (1.0 + amount * 2.0).ln();
    let brightness = (log_density / max_log_density).clamp(0.0, 1.0).powf(0.58);
    let white_hot = ((brightness - 0.76) * 0.8).clamp(0.0, 0.35);
    let mut color = [0; 3];
    for channel in 0..3 {
        let average = pixel[channel] / amount;
        let gamma_corrected = average * (1.0 - white_hot) + white_hot;
        color[channel] = (gamma_corrected * brightness * 255.0).min(255.0) as u8;
    }
    color
}

fn apply_variation(variation: Variation, point: [f32; 3], phase: f32, random: u32) -> [f32; 3] {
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
        Variation::Horseshoe => {
            let radius = (x * x + y * y).sqrt().max(0.0001);
            [(x - y) * (x + y) / radius, 2.0 * x * y / radius, z]
        }
        Variation::Polar => {
            let radius = (x * x + y * y).sqrt();
            [y.atan2(x) / std::f32::consts::PI, radius - 1.0, z]
        }
        Variation::Disc => {
            let radius = (x * x + y * y).sqrt();
            let angle = y.atan2(x) / std::f32::consts::PI;
            let disc_angle = std::f32::consts::PI * radius;
            [angle * disc_angle.sin(), angle * disc_angle.cos(), z]
        }
        Variation::Heart => {
            let radius = (x * x + y * y).sqrt();
            let angle = y.atan2(x);
            [
                radius * (angle * radius).sin(),
                -radius * (angle * radius).cos(),
                z,
            ]
        }
        Variation::Popcorn => {
            let frequency = 2.0 + 0.2 * phase.sin();
            [
                x + 0.24 * (frequency * y).sin(),
                y + 0.24 * (frequency * x).sin(),
                z + 0.18 * (frequency * (x - y)).sin(),
            ]
        }
        Variation::Julia => {
            let radius = (x * x + y * y).sqrt().sqrt();
            let mut angle = 0.5 * y.atan2(x);
            if random & 1 == 0 {
                angle += std::f32::consts::PI;
            }
            [
                radius * angle.cos(),
                radius * angle.sin(),
                z.signum() * z.abs().sqrt(),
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
    let mut destination = None;
    let mut renderer_mode = RendererMode::Auto;
    let mut audio_enabled = true;
    let mut render_config = RenderConfig::high();
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        if argument == "--renderer" {
            renderer_mode = match args.next().as_deref() {
                Some("auto") => RendererMode::Auto,
                Some("cpu") => RendererMode::Cpu,
                Some("gpu") => RendererMode::Gpu,
                _ => return Err("renderer must be one of: auto, cpu, gpu".into()),
            };
        } else if argument == "--no-audio" {
            audio_enabled = false;
        } else if argument == "--low-res" {
            render_config = RenderConfig::low();
        } else if argument.starts_with("rtmp://") || argument.starts_with("rtmps://") {
            if destination.replace(argument).is_some() {
                return Err("expected exactly one RTMP destination URL".into());
            }
        } else {
            return Err(
                "usage: electrostatic-cat <rtmp[s]://destination/stream-key> [--renderer auto|cpu|gpu] [--low-res] [--no-audio]"
                    .into(),
            );
        }
    }
    let destination = destination.ok_or(
        "usage: electrostatic-cat <rtmp[s]://destination/stream-key> [--renderer auto|cpu|gpu] [--low-res] [--no-audio]",
    )?;

    let mut renderer = match renderer_mode {
        RendererMode::Cpu => {
            eprintln!("Using CPU renderer");
            VideoRenderer::Cpu(FlameRenderer::with_config(render_config))
        }
        RendererMode::Gpu => {
            let renderer = GpuRenderer::new(false, render_config).map_err(io::Error::other)?;
            eprintln!("Using GPU renderer");
            VideoRenderer::Gpu(renderer)
        }
        RendererMode::Auto => match GpuRenderer::new(true, render_config) {
            Ok(renderer) => {
                eprintln!("Using GPU renderer");
                VideoRenderer::Gpu(renderer)
            }
            Err(error) => {
                eprintln!("GPU unavailable ({error}); falling back to CPU renderer");
                VideoRenderer::Cpu(FlameRenderer::with_config(render_config))
            }
        },
    };

    let mut ffmpeg_command = Command::new("ffmpeg");
    ffmpeg_command.args([
        "-hide_banner",
        "-loglevel",
        "warning",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgb24",
        "-video_size",
        &format!("{}x{}", render_config.width, render_config.height),
        "-framerate",
        &FRAME_RATE.to_string(),
        "-i",
        "-",
    ]);
    if audio_enabled {
        let source = audio_source();
        ffmpeg_command.args(["-re", "-f", "lavfi", "-i", &source]);
        ffmpeg_command.args(["-map", "0:v:0", "-map", "1:a:0", "-af", AUDIO_FILTER]);
        ffmpeg_command.args(["-c:a", "aac", "-b:a", "160k", "-ar", "48000", "-ac", "2"]);
    } else {
        ffmpeg_command.args(["-map", "0:v:0", "-an"]);
    }
    let mut ffmpeg = ffmpeg_command
        .args([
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

    let result = send_video(&mut ffmpeg, &mut renderer);
    if let Err(error) = result {
        let status = ffmpeg.wait()?;
        if !status.success() {
            return Err(format!("ffmpeg exited with {status}: {error}").into());
        }
        return Err(error);
    }
    Ok(())
}

fn send_video(
    ffmpeg: &mut Child,
    renderer: &mut VideoRenderer,
) -> Result<(), Box<dyn std::error::Error>> {
    let stdin = ffmpeg
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("could not open ffmpeg input"))?;
    let mut input = BufWriter::new(stdin);
    let mut frame_number = 0u32;
    let mut frame = vec![0; renderer.config().width * renderer.config().height * 3];

    loop {
        let frame_start = Instant::now();
        renderer
            .render(&mut frame, frame_number)
            .map_err(io::Error::other)?;
        input.write_all(&frame)?;
        input.flush()?;
        frame_number = frame_number.wrapping_add(1);

        if let Some(status) = ffmpeg.try_wait()? {
            return Err(io::Error::other(format!(
                "ffmpeg exited before the stream ended with {status}"
            ))
            .into());
        }

        thread::sleep(FRAME_DURATION.saturating_sub(frame_start.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_audio_is_stereo_and_uses_spacious_echo() {
        let source = audio_source();
        assert!(source.starts_with("aevalsrc=exprs='"));
        assert!(source.ends_with(":s=48000:c=stereo"));
        assert!(source.contains("mod(floor(t/24),9)"));
        assert!(source.contains("floor(t*2)"));
        assert!(source.contains("0.28*"));
        assert!(source.contains("0.14*if(gt(eq(mod(floor(t*2),4),3)"));
        assert!(source.contains("0.045*if(gt(eq(mod(floor(t*4),2),1)"));
        assert!(source.contains("pow(max(0,sin(PI*mod(t*2,1))),2)"));
        assert!(AUDIO_FILTER.starts_with("acompressor="));
        assert!(AUDIO_FILTER.contains("loudnorm=I=-14:TP=-1.0"));
        assert!(AUDIO_FILTER.ends_with("alimiter=limit=0.891:level=false"));
    }

    #[test]
    fn ffmpeg_can_render_the_procedural_audio_chain() {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            eprintln!("skipping FFmpeg audio test: ffmpeg is unavailable");
            return;
        }
        let output = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                &audio_source(),
                "-af",
                AUDIO_FILTER,
                "-t",
                "1",
                "-f",
                "null",
                "-",
            ])
            .output()
            .expect("ffmpeg should start");
        assert!(
            output.status.success(),
            "ffmpeg rejected audio chain: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn gpu_compute_shader_parses_and_validates() {
        let shader = naga::front::wgsl::parse_str(include_str!("flame.wgsl"))
            .unwrap_or_else(|error| panic!("{error}"));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&shader)
        .expect("GPU compute shader should validate");
    }

    #[test]
    fn gpu_renderer_produces_a_visible_frame_when_an_adapter_is_available() {
        let config = RenderConfig::low();
        let mut gpu = match GpuRenderer::new(false, config) {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("skipping GPU render test: {error}");
                return;
            }
        };
        let mut frame = vec![0; config.width * config.height * 3];

        gpu.render(&mut frame, 0)
            .expect("GPU should generate a frame");
        let lit_pixels = frame
            .chunks_exact(3)
            .filter(|pixel| **pixel != [0, 0, 0])
            .count();
        assert!(
            lit_pixels > 500,
            "GPU rendered only {lit_pixels} lit pixels"
        );
    }

    #[test]
    fn low_resolution_mode_reduces_frame_and_sample_counts() {
        let config = RenderConfig::low();
        assert_eq!(config.width * config.height, WIDTH * HEIGHT / 4);
        assert_eq!(config.points_per_frame, POINTS_PER_FRAME / 4);

        let mut renderer = FlameRenderer::with_config(config);
        let mut frame = vec![0; config.width * config.height * 3];
        renderer.render(&mut frame, 0);

        assert_eq!(frame.len(), LOW_WIDTH * LOW_HEIGHT * 3);
        assert!(frame.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]));
    }

    #[test]
    fn renders_colored_flame_and_rotates_the_view() {
        let mut renderer = FlameRenderer::with_config(RenderConfig::high());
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
        let variations = VARIATIONS;
        let mut outputs = Vec::new();
        for variation in variations {
            let initial = apply_variation(variation, point, 0.0, 1);
            let evolved = apply_variation(variation, point, 1.7, 1);
            assert!(initial.into_iter().all(f32::is_finite));
            assert!(evolved.into_iter().all(f32::is_finite));
            outputs.push(initial);
        }
        outputs.sort_by(|a, b| a[0].total_cmp(&b[0]));
        outputs.dedup();
        assert_eq!(outputs.len(), variations.len());
        assert_ne!(
            apply_variation(Variation::Julia, point, 0.0, 0),
            apply_variation(Variation::Julia, point, 0.0, 1)
        );

        let mut variation = Variation::Swirl;
        for _ in 0..variations.len() {
            variation = variation.next();
        }
        assert!(matches!(variation, Variation::Swirl));
    }

    #[test]
    fn density_tone_mapping_reveals_fine_detail_and_keeps_hotspots_bright() {
        let max_log_density = (1.0_f32 + 8.0).ln();
        let faint = tone_map_density([0.0002, 0.0001, 0.0001, 0.0002], max_log_density);
        let bright = tone_map_density([1.0, 0.8, 0.4, 2.0], max_log_density);

        assert!(faint.iter().any(|channel| *channel > 0));
        assert!(bright[0] > faint[0]);
        assert!(bright[0] > bright[2]);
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
        let mut renderer = FlameRenderer::with_config(RenderConfig::high());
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
