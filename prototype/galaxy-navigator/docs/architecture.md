# Galactic Navigator architecture and simulation boundaries

## Runtime implementations

The project has two deliberately separate renderers:

1. Native Rust + Bevy under `native/` is the primary desktop application.
2. Three.js/WebGL under the parent prototype directory is a retained browser reference and visual comparison target.

Both read the shared demonstration fixture at `data/local-neighbourhood.json`. The browser implementation is not a runtime dependency of the native application.

## Native architecture

- `native/src/astro.rs` owns typed distance units and f64 equatorial-to-Cartesian calculations.
- `native/src/spatial.rs` owns bounded 3D tile bounds, Morton keys and radius queries.
- `native/src/render.rs` owns deterministic camera-distance LOD classification and compact instance-record grouping for benchmarks.
- `native/src/cache.rs` owns byte-budgeted in-memory LRU and atomic disk-cache storage.
- `native/src/streaming.rs` owns the asynchronous tile request queue, fixed worker pool, HTTP streaming, cancellation generations, payload validation, decoding and telemetry.
- `native/src/main.rs` owns Bevy scene entities, mesh/material LOD buckets, input, camera, HUD and the demonstration flight loop.
- `native/src/bin/pipeline_bench.rs` owns the repeatable headless CPU/data-path benchmark.
- `native/Cargo.toml` pins the Bevy dependency line at 0.20.1.
- `data/local-neighbourhood.json` owns the approximate demonstration stars and pulsar bearing directions.

The simulation keeps authoritative local positions in f64. Bevy render transforms are f32, so the renderer is a visualization layer rather than the authoritative astronomical state store.

## Renderer, automatic instancing and LOD

Stars share mesh and material handles inside each LOD/material bucket. Bevy's automatic mesh instancing batches matching handles into instanced draws. Geometry tiers use decreasing UV sphere resolutions (16×10, 8×5, 4×3) and distance-based visibility cutoffs at 12, 80 and 500 light-years.

The current desktop scene materializes at most 10,000 catalogue objects as interactive ECS entities. This is an intentionally bounded first-stage renderer, not a claim that millions of ECS entities are efficient. Galaxy-scale distant structure should use aggregate density/procedural representations. A custom storage-buffer/indirect-draw renderer should be considered only after target-hardware profiling demonstrates a need.

## Spatial index contract

The index partitions a finite physical 3D bounds cube into \(2^{level}\) cells per axis and interleaves quantized x/y/z bits into a 64-bit Morton key (maximum level 21). Radius queries first compute the enclosing tile range, enforce a maximum candidate-tile count, then apply an exact squared-distance test to points in those tiles.

HEALPix remains a separate tool for angular sky regions. Do not confuse a sky direction with a physical 3D point without a distance.

## Tile loading, cache and network boundary

The app has zero catalogue network traffic on startup. If `GALACTIC_TILE_BASE_URL` is configured, pressing T for the selected star requests one tile using dataset/release/level/Morton identity. Each new T request advances the generation; stale queued/in-flight responses are cancelled or discarded.

The loader has a bounded Tokio mpsc request queue, a fixed worker count, bounded result queue, duplicate-request coalescing, request timeouts, streamed transfer accounting, per-tile/session byte budgets, bounded Zstandard decompression, off-thread JSON parsing, provenance/identity/record validation, memory LRU cache and atomic disk cache. Disk work and parsing use `spawn_blocking`; render/update systems use non-blocking `try_send`/`try_recv` only.

The tile URL is a provider-neutral interface. The current client maps physical coordinates into a fixed cube of [-100,000, +100,000] light-years on each axis at Morton level 12 (approximately 48.8 LY per cell edge); a compatible tile service must use this exact origin/bounds/level mapping. No direct ESA Gaia TAP adapter is included: a separate tile service must run server-side ADQL with spatial bounds and selected columns, then emit the versioned tile envelope. Do not copy the archive to the client.

## Benchmarks and observability

The headless benchmark measures fixture parse time, synthetic index build, radius-query p50/p95, LOD distribution, estimated compact instance payload size and process RSS high-water mark where available. Its network transfer is deliberately zero. It does not open the renderer and reports no GPU frame time.

The windowed application reports scene setup and rolling wall-clock frame-interval average/p95/FPS. These are application frame-cadence metrics, not GPU timestamp queries. A target-hardware run with a graphics profiler or GPU timestamp instrumentation is required to establish GPU execution time, graphics memory and draw-call counts; CPU-only numbers are not a substitute.

## Coordinate contract

The demo uses the following equatorial axes:

- +X: right ascension 0 degrees, declination 0 degrees.
- +Y: right ascension 90 degrees, declination 0 degrees.
- +Z: north celestial pole.

For right ascension alpha, declination delta and distance d:

- x = d cos(delta) cos(alpha)
- y = d cos(delta) sin(alpha)
- z = d sin(delta)

Angles are converted from degrees to radians. Future coordinate types must distinguish direction-only values, barycentric positions, heliocentric positions and local star-system positions. Never treat right ascension/declination as a 3D point without a range or distance.

## Navigation contract

Pulsars are displayed as direction vectors ending on a fixed visualization shell. The shell radius is a rendering convenience and has no physical meaning. The current marker list is not a pulsar timing solution or a spacecraft position fix.

A real XNAV estimator must ingest pulsar timing ephemerides, observation time tags, detector noise, spacecraft clock state, reference-frame transforms and measurement uncertainty. The estimator must expose uncertainty and integrity status rather than returning an unqualified position.

## Flight contract

The current native flight demonstration uses constant-velocity transit: transit years = distance in light-years / speed as a fraction of c. Time compression changes how quickly simulation time advances relative to wall-clock time; it does not change physical distance or transit duration. Acceleration, deceleration, gravity, relativistic dynamics, navigation uncertainty and multi-body interactions remain future work.

## Data provenance

The bundled fixture is hand-curated approximate demonstration data. It is not a Gaia DR4/DR3 export, is not epoch-propagated and does not include full astrometric covariance. Remote tiles must preserve dataset/release identity, source, reference frame, epoch, units, licence/attribution, source identifiers and optional content checksum.

See [data delivery and performance policy](data-delivery-and-performance.md) for the size limits, validation gates and archive references.

## Clean-room and licensing boundary

All Galactic Navigator code is independently authored. The original Homeworld source and assets remain separate and have a restrictive licence. Do not copy or redistribute legacy code, artwork, sound, levels or other assets without resolving the applicable rights.


## Target-GPU profiling contract

The deterministic renderer stress mode is opt-in via `GALACTIC_PROFILE_STAR_COUNT` and is capped by the same 10,000 interactive-object ceiling. It adds seeded synthetic positions across the High/Medium/Low camera-distance bands and reuses the application's shared mesh/material handles. It does not change the astronomy fixture or the network state.

`native/profile-gpu.sh` requires a real desktop display and records hardware/driver identification, application logs, process peak RSS/CPU time, the headless pipeline benchmark and one-second NVIDIA telemetry where supported. Optional MangoHud and Bevy Tracy captures add frame pacing and render-queue tracing. It refuses Xvfb/software renderer fallback so that a profile cannot be mistaken for a target-GPU result.

The self-hosted Actions workflow queues on pushes to the trusted feature branch and supports manual dispatch. It requires the user's own runner labelled `gpu`, runs the Rust validation suite and then the windowed capture, and has no pull-request trigger. Do not run untrusted code on this runner.
