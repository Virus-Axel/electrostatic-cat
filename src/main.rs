use std::env;
use std::io::{self, BufWriter, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;
const FRAME_RATE: u32 = 30;
const FRAME_DURATION: Duration = Duration::from_nanos(1_000_000_000 / FRAME_RATE as u64);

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

    loop {
        let frame_start = Instant::now();
        render_frame(&mut frame, frame_number);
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

fn render_frame(frame: &mut [u8], frame_number: u32) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let offset = (y * WIDTH + x) * 3;
            frame[offset] =
                (x as u32 * 255 / WIDTH as u32).wrapping_add(frame_number.wrapping_mul(2)) as u8;
            frame[offset + 1] =
                (y as u32 * 255 / HEIGHT as u32).wrapping_add(frame_number.wrapping_mul(3)) as u8;
            frame[offset + 2] = ((x + y) as u32 * 255 / (WIDTH + HEIGHT) as u32)
                .wrapping_add(frame_number.wrapping_mul(5)) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_full_color_frames_and_animates_them() {
        let mut first = vec![0; WIDTH * HEIGHT * 3];
        let mut next = vec![0; WIDTH * HEIGHT * 3];
        render_frame(&mut first, 0);
        render_frame(&mut next, 1);

        assert_eq!(first.len(), WIDTH * HEIGHT * 3);
        assert_eq!(&first[0..3], &[0, 0, 0]);
        assert_eq!(&first[(HEIGHT - 1) * WIDTH * 3..][0..3], &[0, 254, 91]);
        assert_ne!(first, next);
        assert!(first.chunks_exact(3).any(|pixel| pixel[0] != pixel[1]));
    }
}
