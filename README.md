# electrostatic-cat

An initial streaming prototype for the 3D fractal-flame project. It generates
an animated full-color gradient and sends it to an RTMP or RTMPS destination
using FFmpeg.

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
The stream is 1280x720 at 30 fps, encoded as H.264 in an FLV container. Stop it
with Ctrl-C.
