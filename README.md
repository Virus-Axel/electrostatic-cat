# electrostatic-cat

A CPU 3D fractal-flame streaming prototype. It iterates a set of weighted
affine maps and nonlinear variations, accumulates point density and color,
then slowly rotates the projected flame. The affine maps, variation blend,
nonlinear parameters, and palette all drift smoothly over time so the flame
continually evolves without abruptly changing to a new random image. FFmpeg
sends the animated result to an RTMP or RTMPS destination.

The flame cycles through swirl, spherical, sinusoidal, horseshoe, polar, disc,
heart, popcorn, and Julia variations. Log-density tone mapping, gamma lift, and
white-hot highlights bring out faint filaments while preserving bright cores.

The camera now flies through the flame on a looping path, with changing
heading, pitch, and roll for an immersive moving viewpoint. The path keeps the
camera aimed toward the flame, and increased sampling plus slower density decay
help keep the close-up view continuously visible.

## Requirements

- Rust and Cargo
- FFmpeg installed and available as `ffmpeg` on `PATH`, built with `libx264`

## Stream

Pass the destination URL as the sole argument. For Twitch, use the server URL
and stream key from your Twitch streaming settings:

```sh
cargo run --release -- rtmp://live.twitch.tv/app/YOUR_STREAM_KEY
```

For a secure/custom RTMP endpoint, pass its `rtmps://` or `rtmp://` URL instead.
The stream is 1280x720 at 30 fps, encoded as H.264 in an FLV container. The
renderer currently computes 140,000 flame iterations per frame on the CPU; run
with `--release` for streaming. Stop it with Ctrl-C.
