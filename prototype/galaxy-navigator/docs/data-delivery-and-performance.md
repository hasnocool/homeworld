# Astronomical data delivery and performance policy

## Objective

Render a convincing, navigable Milky Way without making the desktop application a mirror of an astronomical archive. Catalogue size must never determine startup time, memory use, or the amount of data transferred for a single camera movement.

**The application must not download or bundle an entire survey release.** Gaia DR4 is reported at approximately 400 TB and 2.8 billion sources, with additional epoch products accounting for a substantial fraction of the volume. That is a research archive, not an application asset.

Reference:
- [Max Planck Institute for Astronomy — Gaia DR4 release (2 December 2026)](https://www.mpia.de/6498503/2026_12_GaiaDR4_EN)
- [ESA Gaia DR4 — Tabular Access Protocol (TAP) and ADQL](https://gea.esac.esa.int/archive/documentation/GDR4/Gaia_archive/chap_archive/sec_cu9arch_intro/ssec_cu9arch_TAP.html)

## Current application state

The native application embeds and parses the small hand-curated `local-neighbourhood.json` fixture and performs zero catalogue network requests at startup. If a tile service URL is configured, a user must select a star and press T to request a tile. There is no automatic survey download and no direct Gaia TAP client.

## Non-negotiable runtime rules

1. **Offline-first startup.** Initial launch performs zero catalogue network requests.
2. **No bulk archive download.** Never download a full Gaia release, epoch table, spectrum collection or other all-sky/all-source archive for normal gameplay.
3. **Bound every query.** Remote query services must use spatial predicates, selected columns, explicit row/byte limits, timeouts and cancellation.
4. **Fetch only the required data tier.** Galaxy overview, navigation markers, target details and observation products are different workloads.
5. **Bound concurrency and queues.** Camera/view requests must not create unlimited work; stale requests are cancelled and overlapping tile requests are deduplicated.
6. **Never block the render/update thread.** Network work is asynchronous; parsing, decompression and disk writes run on bounded background tasks.
7. **Separate data count from render count.** Bulk records are rendered through GPU batching/instancing and distance LOD. Interactive ECS entities are capped at 10,000 in the current application.
8. **Preserve provenance.** Each tile retains source, release/table, reference frame, coordinate epoch, units, licence/attribution and source identifiers.

## Four data tiers

| Tier | Purpose | Data strategy |
|---|---|---|
| 0 — Galaxy overview | Show the Milky Way at long range | Procedural structure plus compact density/colour summaries. No individual star records required. |
| 1 — Visible star field | Give nearby areas believable stellar detail | Coarse magnitude-limited spatial tiles for the current view and navigation volume. |
| 2 — Selected system | Inspect a star, system or destination | Small source record set with astrometry, uncertainty, classification and identifiers. |
| 3 — Research/observation | Light curves, epoch astrometry, spectra and other deep products | Explicit user action for selected source(s) only. Separate request, visibly reported size, cancellable. |

## Spatial query and tile strategy

- Use Morton-coded 3D tiles for physical positions and distance-aware navigation queries. The native index supports levels up to 21, exact radius filtering and a maximum candidate-tile guard.
- Use HEALPix where the query is naturally angular on the celestial sphere. It is not a complete 3D distance-aware index.
- Keep sky directions and physical 3D positions as distinct types.
- Use aggregate density/procedural detail for galaxy-scale views. Never download all individual stars and hide most of them.
- Deduplicate immutable tile identities by dataset + release + level + Morton key.
- The native tile client accepts bounded JSON or Zstandard-compressed JSON payloads. Compressed bytes and decoded bytes have independent ceilings.
- Production tile generation must be server-side and source-aware; no monolithic JSON survey file is permitted.

## Current runtime budgets

These are enforced conservative defaults, configurable through `LoaderConfig`. They are ceilings, not measured requirements.

| Resource | Default ceiling |
|---|---:|
| Network transfer during startup | 0 bytes |
| Automatic background transfer per session | 64 MiB |
| Compressed tile payload | 4 MiB |
| Decoded tile payload | 16 MiB |
| Concurrent tile workers | 2 |
| Pending tile requests | 8 |
| Pending tile results | 10 |
| In-memory raw tile cache | 512 MiB |
| On-disk raw tile cache | 2 GiB |
| Records per tile | 100,000 |
| Interactive catalogue ECS entities | 10,000 |
| HTTP request timeout | 12 seconds |

The HTTP stream is checked chunk by chunk. A chunk already received from the transport may cross a session threshold; actual received bytes are counted and the stream is stopped immediately. No additional retry loop is enabled. Cache writes are atomic; memory entries use LRU eviction and disk entries use oldest-written eviction.

## Asynchronous loading and cancellation

Implemented:
- fixed worker count and bounded Tokio request/result channels;
- non-blocking `try_request`/ `try_recv` entry points;
- duplicate in-flight request coalescing;
- monotonically increasing view generation to cancel stale queued/in-flight requests;
- request timeout and redirect prohibition;
- streamed response body with per-tile and per-session byte accounting;
- bounded Zstandard decompression and JSON parsing on blocking worker tasks;
- validation of tile identity, schema, record count, finite coordinates and provenance fields;
- byte-budgeted in-memory LRU cache and atomic disk cache with size enforcement.

Not implemented:
- direct ESA TAP/ADQL adapter or deployable tile-generation service;
- automatic camera-frustum prefetch (tile requests are currently user-triggered with T);
- cache background compaction, delta updates or persistent HTTP ETag revalidation;
- retry/backoff policy for transient failures;
- custom storage-buffer/indirect-draw renderer beyond Bevy's built-in batched instancing of bounded ECS stars.

## Benchmarks and acceptance evidence

The headless benchmark records fixture parse time, deterministic synthetic index build time, radius-query p50/p95, LOD distribution, estimated compact instance payload bytes, offline network bytes and process RSS high-water mark when available. The windowed app logs scene setup and rolling wall-clock frame-interval average/p95/FPS; these are application frame cadence metrics, not GPU timestamp-query measurements. Headless frame time is intentionally null. GPU execution time, VRAM and draw-call counts require a target-GPU profiler or explicit GPU timestamp instrumentation.

Required evidence before raising limits or attaching a live science catalogue:
- [ ] Actual stable Rust CI run passes format, check, tests and Clippy.
- [ ] Offline launch proves zero catalogue requests.
- [ ] Local HTTP integration tests prove bounded successful loading and oversized-response rejection.
- [ ] Zstandard decompression limit and checksum rejection tests pass.
- [ ] Cache tests prove memory/disk ceilings are respected.
- [ ] Stale-generation cancellation and duplicate coalescing are exercised.
- [ ] Target-GPU run records frame-time p50/p95, GPU memory, visible instance count and draw-call counts.
- [ ] Provider integration proves server-side spatial filters, selected columns, row limits and provenance.
- [ ] Source, release, frame, epoch, units, licence and checksums are retained.

Until a live provider and target-hardware benchmark pass these gates, the application remains an offline demonstration plus an optional provider-neutral tile client. It does not mirror Gaia.


## Target hardware validation

The code and benchmark are not proof of target-GPU performance. Use `native/profile-gpu.sh` on a real interactive Linux session to collect the actual GPU model, driver, Vulkan adapter, app logs, process high-water RSS and (where installed) GPU utilisation/VRAM/temperature/power samples. Add MangoHud for frame pacing/GPU stats and Bevy Tracy RenderQueue capture for GPU queue timings. Keep clean and instrumented runs separate.

Run `.github/workflows/native-gpu-profile.yml` on a trusted self-hosted runner labelled `gpu` when hosted GitHub runners cannot be allocated. It queues on pushes to the trusted feature branch and supports manual dispatch; it has no pull-request trigger.
