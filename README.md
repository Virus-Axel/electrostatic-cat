# electrostatic-cat

A 3D fractal-flame streaming prototype. It iterates a set of weighted affine
maps and nonlinear variations, accumulates point density and color, then
slowly rotates the projected flame. The affine maps, variation blend,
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
- FFmpeg `aevalsrc`, `aecho`, `loudnorm`, and `alimiter` filters for the default
  procedural soundtrack
- A Vulkan, Direct3D 12, Metal, or OpenGL-capable GPU for GPU rendering

## Stream

Pass the destination URL as the argument. The default `auto` renderer uses a
compatible GPU when available and otherwise falls back to CPU. Select a
renderer explicitly with `--renderer gpu` or `--renderer cpu`. The GPU backend
uses `wgpu` compute shaders for the flame iterations and projection, then reads
generated samples back for density accumulation, tone mapping, and FFmpeg.
By default, FFmpeg also mixes a generated stereo synth soundtrack into the
stream. The bass chord, arpeggio, and house-drum pattern follow the same
nine variations as the flame—in order: swirl, spherical, sinusoidal,
horseshoe, polar, disc, heart, popcorn, and Julia. The chord changes with
each 24-second variation; melody intervals and kick/clap/hat accents also
shift between sections. A four-on-the-floor kick, backbeat clap, and syncopated
closed hats give it a space-house groove.
Detuned stereo voices, compression, and echo add movement and space. The mix
is loudness-normalized to -14 LUFS and limited to -1 dBTP before encoding.
Pass `--no-audio` to stream video only.
Use `--low-res` to stream at 640x360 with 35,000 samples per frame instead of
1280x720 with 140,000 samples. This reduces both rendering work and output
resolution on lower-performance machines.

```sh
cargo run --release -- --renderer gpu rtmp://live.twitch.tv/app/YOUR_STREAM_KEY
```

For a lower-performance machine:

```sh
cargo run --release -- --low-res rtmp://live.twitch.tv/app/YOUR_STREAM_KEY
```

For a secure/custom RTMP endpoint, pass its `rtmps://` or `rtmp://` URL instead.
The stream is H.264 in an FLV container at 30 fps. The renderer processes
140,000 samples per frame by default; the GPU backend iterates each sample 40
times. Run with `--release` for streaming. Stop it with Ctrl-C.
