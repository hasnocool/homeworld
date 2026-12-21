# Galactic Navigator — native Bevy prototype

This is the primary native 3D demonstration. The sibling browser/Three.js prototype remains available as a visual reference and is not being removed.

## Requirements

- Current stable Rust toolchain compatible with Bevy 0.20.1.
- Linux graphics/window dependencies required by Bevy's winit backend.
- A working supported graphics driver.

## Run

From this directory:

- `cargo run --release` — launch the desktop application.
- `cargo test` — run astronomy, spatial-index, cache and loader tests.
- `cargo run --release --bin pipeline-bench` — run the deterministic 250,000-record CPU data-path benchmark.
- `cargo run --release --bin pipeline-bench -- --smoke` — smaller CI benchmark.

## Controls

- Arrow keys: orbit the camera around the vessel.
- Plus/minus: zoom.
- Click a star: select it and set it as destination.
- Space: initiate burn, or pause/resume active flight.
- 1: real-time clock; 2: 10,000x; 3: 1,000,000x; 4: 100,000,000x.
- T: request the selected star's spatial tile, but only when a tile service is configured.

## Renderer and level of detail

Catalogue stars share mesh and material handles within three geometry tiers. Bevy's built-in mesh batching automatically renders matching mesh/material instances together, avoiding a separate draw call per regular star in the same LOD/material bucket.

- High detail: UV sphere 16 sectors × 10 stacks, under 12 light-years from the camera.
- Medium detail: 8 × 5, from 12 to 80 light-years.
- Low detail: 4 × 3, from 80 to 500 light-years.
- Culled: beyond 500 light-years.
- Interactive catalogue entities are capped at 10,000. Larger-scale galaxy appearance must use aggregate density/procedural rendering, not one ECS entity per catalogue source.

The current renderer uses Bevy automatic instancing over bounded ECS star entities. The CPU instance-batch utility is used by the benchmark to estimate the compact per-star instance payload. A custom GPU storage-buffer/indirect-draw renderer is a later optimization only if profiling shows the bounded Bevy path is insufficient.

## Astronomical tile loading

The application is offline-first. It makes **zero catalogue requests at startup**. To enable optional on-demand tiles, configure a tile-service base URL before launching:

```bash
export GALACTIC_TILE_BASE_URL="https://tiles.example.net"
export GALACTIC_TILE_DATASET="gaia"
export GALACTIC_TILE_RELEASE="dr4"
export GALACTIC_TILE_CACHE="$HOME/.cache/galactic-navigator/astronomy"
cargo run --release
```

Select a star and press T (level 12 Morton tile over the fixed [-100,000, +100,000] LY coordinate cube). The client requests:

```text
GET /tiles/{dataset}/{release}/{level}/{morton}.json
```

The service must return schema version 1 with a bounded tile envelope. Tile keys use a fixed application coordinate cube of x/y/z = [-100,000, +100,000] light-years, quantized at level 12 (about 48.8 light-years per cell edge); service-side tiling must use the identical origin, bounds and Morton interleave. Required provenance fields are `source`, `referenceFrame`, `epoch`, `units` and `licence`. Each star record contains `id`, `xLy`, `yLy`, `zLy` and optional `magnitude`. The response may be plain JSON or a Zstandard-compressed JSON body; compression is detected from the Zstandard frame signature. An optional `x-content-sha256` response header is checked against the downloaded response body.

Example response:

```json
{
  "schemaVersion": 1,
  "tileId": {
    "dataset": "gaia",
    "release": "dr4",
    "level": 8,
    "morton": 8388608
  },
  "source": "provider-and-table-identifier",
  "referenceFrame": "ICRS",
  "epoch": "J2016.0",
  "units": "light-years",
  "licence": "source licence and attribution",
  "contentHash": null,
  "stars": [
    { "id": "source-identifier", "xLy": 4.37, "yLy": 0.0, "zLy": 0.0, "magnitude": 1.2 }
  ]
}
```

This repository contains the client protocol and bounded loader, **not a live Gaia TAP-to-tile service**. A provider adapter must use server-side spatial predicates, explicit column projections, row limits and provenance. It must never mirror the Gaia archive. The service's tile generation and query policy are a separate deployable component.

### Runtime budgets

The conservative defaults are 2 worker tasks, an 8-request queue, a 10-result queue, a 12-second request timeout, 4 MiB per transferred tile, 16 MiB decoded per tile, 100,000 records per tile, 64 MiB transferred per session, 512 MiB memory cache and 2 GiB disk cache. These values are enforced/configurable in `LoaderConfig`; the interactive Bevy entity cap remains 10,000.

The loader uses non-blocking bounded enqueue/result channels, duplicate-request coalescing, request-generation cancellation, streamed byte accounting, HTTP timeouts, bounded Zstandard decompression, off-thread decoding and disk writes, byte-budgeted LRU memory caching, and atomic disk-cache writes with oldest-written eviction. A received HTTP chunk can cross the session threshold by at most the already-in-flight chunk(s); the transfer is stopped immediately and actual received bytes remain recorded.

No service URL is configured by default. Pressing T without one reports that the integration is disabled. No retry loop or direct ESA TAP adapter is included yet.

## Benchmarks and telemetry

The headless benchmark emits JSON containing fixture parsing, synthetic spatial-index build time, radius-query p50/p95, LOD counts, estimated compact instance payload bytes, offline network bytes and process RSS high-water mark when available.

The windowed app logs scene setup time and rolling wall-clock frame-interval average/p95/FPS every five seconds. This is application frame cadence, not a GPU timestamp-query measurement. The headless benchmark deliberately reports frame time as null. GPU execution time, VRAM use and draw-call counts require a graphics profiler or GPU timestamp instrumentation on the target driver. CI runs the smoke benchmark and stores its JSON output as a workflow artifact.

For meaningful comparisons, record the commit, machine/CPU/GPU, driver, build profile, test size, cache state and whether the run is headless or windowed. Do not compare an RSS estimate from the headless process with GPU memory or claim GPU frame-rate improvements from the CPU-only benchmark.

## Implemented

- Native Bevy 3D star field, selectable markers and vessel navigation.
- Shared mesh/material handles for Bevy automatic instancing.
- Camera-distance geometry LOD and frustum visibility culling.
- 3D Morton spatial tile index and bounded radius queries.
- Bounded asynchronous tile loader with transfer/decoded limits, cancellation, deduplication and provenance validation.
- Byte-budgeted memory LRU and atomic disk cache.
- Deterministic CPU data-path benchmark and live frame-time telemetry.

## Scientific and simulation limitations

The fixture is approximate demonstration data, not a Gaia catalogue export. Pulsar markers are schematic bearings, not physical distances and not an XNAV solution. Flight is constant velocity; acceleration, braking, gravity, relativistic dynamics, uncertainty propagation and navigation filters remain future work. Authoritative simulation coordinates are f64; Bevy render transforms are f32.

## Architecture and licensing

Astronomical calculations are independent of the renderer. Bevy visualizes simulation state; it is not the source of truth. The native prototype is clean-room code and does not copy legacy Homeworld code or assets. The legacy source has a restrictive licence; do not assume commercial redistribution rights.


## Target-GPU profiling

Run this script from an interactive desktop session with a supported Vulkan driver and display environment:

```bash
cd prototype/galaxy-navigator/native
./profile-gpu.sh --seconds 90 --stars 10000
```

The script builds the release app, runs the headless data-pipeline smoke benchmark, records OS/Rust/GPU/driver metadata, samples NVIDIA GPU utilisation/VRAM/temperature/power once per second when `nvidia-smi` exists, records process peak RSS/CPU time, and captures Bevy's rolling frame-interval telemetry. It deliberately refuses to use Xvfb or software rendering for the target-GPU run.

Optional instrumentation:
- `./profile-gpu.sh --mangohud` collects MangoHud frame pacing, FPS and supported GPU/VRAM/CPU metrics.
- `./profile-gpu.sh --tracy` enables Bevy's `bevy/trace_tracy` profile and captures a Tracy trace when `tracy-capture` or `capture-release` is installed. Run separate clean and instrumented captures when comparing performance because profilers/overlays add overhead.

The profile stress fixture is generated deterministically with `GALACTIC_PROFILE_STAR_COUNT`, capped so fixture stars plus synthetic stars never exceed 10,000 interactive star entities (currently up to 9,988 synthetic stars). It distributes instances into all three LOD bands and uses the same shared mesh/material handles as the regular star renderer. The small astronomical fixture is not modified.

The Bevy application reports wall-clock frame intervals; these are not GPU execution times. Tracy RenderQueue capture and vendor profiling are needed to measure GPU work. See [Bevy's profiling guide](https://docs.rs/crate/bevy/latest/source/docs/profiling.md), [MangoHud](https://github.com/flightlessmango/MangoHud), and [NVIDIA Nsight Systems](https://docs.nvidia.com/nsight-systems/UserGuide/).

### Optional self-hosted GPU runner

The recent GitHub-hosted jobs failed before starting a runner (runner ID 0 and no executed steps). To run the real GPU gate in Actions, register your Linux desktop through **Repository Settings → Actions → Runners → New self-hosted runner**, and add the custom label `gpu`. Run the runner process as the logged-in desktop user so it inherits `DISPLAY` or `WAYLAND_DISPLAY` and the actual Vulkan device. Do not expose this runner to untrusted pull-request workflows: `.github/workflows/native-gpu-profile.yml` is push-triggered only for the trusted feature branch plus manual dispatch; it has no pull-request trigger and should only run trusted code.

The GPU workflow queues on pushes to `feat/galaxy-navigator-prototype` and also supports manual dispatch. It runs format, compile, tests, Clippy and the real renderer capture on `[self-hosted, linux, x64, gpu]`, then uploads its output directory as a workflow artifact. It does not run on pull-request events. The working copy is formatted before build; the regular hosted workflow remains the committed-source formatting check.
