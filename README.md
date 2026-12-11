# New4 Media Island (GPUI) — proof of concept

A small floating "dynamic island" style media controller written in Rust with
[GPUI](https://crates.io/crates/gpui). It shows the current track, artwork,
an animated neon rim, transport buttons, seek and volume sliders, and an
audio-output picker. Click the pill to expand it; scroll to change volume.

Status: **proof of concept**. Not packaged, not hardened, Linux-first.

## How it works

- The UI polls a local HTTP media backend every ~1 s: `GET /state` returns JSON
  (`title`, `artist`, `status` = `Playing`/`Paused`, `position`, `length`,
  `volume` 0-100, `sink`, `sinks[]`, `art` as `file://` or `http(s)://` URL).
- Controls send `GET /action?cmd=<cmd>&value=<v>` with `cmd` one of
  `play-pause`, `next`, `previous`, `seek`, `volume`, `mute`, `sink`.
- The neon rim is rasterised on the CPU each animation tick and drawn under
  the pill; icons are inline SVGs served from an in-memory asset source.
- `patches/xattr` is a vendored copy of the `xattr` crate used via
  `[patch.crates-io]`.

The real backend (e.g. an MPRIS + PipeWire bridge) is not part of this repo;
`examples/mock_backend.py` implements the same API with in-memory state.

## Run

```sh
# 1. start the mock backend (or point at your own)
python3 examples/mock_backend.py &

# 2. optional configuration, see .env.example
export NEW4_ISLAND_BACKEND=http://127.0.0.1:18746
export NEW4_ISLAND_X=791 NEW4_ISLAND_Y=46

# 3. build and run
cargo run --release
```

Requires a Rust toolchain and GPUI's Linux system dependencies (Wayland/X11,
Vulkan, fontconfig). The UI uses the "Adwaita Sans" font if available.
