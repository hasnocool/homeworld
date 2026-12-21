# Astronomical data delivery and performance policy

## Objective

Render a convincing, navigable Milky Way without making the desktop application a mirror of an astronomical archive. Catalogue size must never determine startup time, memory use, or the amount of data transferred for a single camera movement.

**The application must not download or bundle an entire survey release.** Gaia DR4 is reported at approximately 400 TB and 2.8 billion sources, with additional epoch products accounting for a substantial fraction of the volume. That is a research archive, not an application asset.

Reference:
- [Max Planck Institute for Astronomy — Gaia DR4 release (2 December 2026)](https://www.mpia.de/6498503/2026_12_GaiaDR4_EN)
- [ESA Gaia DR4 — Tabular Access Protocol (TAP) and ADQL](https://gea.esac.esa.int/archive/documentation/GDR4/Gaia_archive/chap_archive/sec_cu9arch_intro/ssec_cu9arch_TAP.html)

## Current implementation: deliberately small

The native prototype currently embeds the small `local-neighbourhood.json` demonstration fixture at compile time. It makes no network requests and does not download Gaia data. At startup it parses the fixture and creates one Bevy entity per star/pulsar marker.

That is suitable for the current tiny fixture only. Do not scale this by replacing the JSON file with a large catalogue: parsing one giant JSON document and creating one ECS entity per catalogue row would make startup, memory and rendering costs grow with the dataset.

## Non-negotiable runtime rules

1. **Offline-first startup.** Initial launch performs zero catalogue network requests. The bundled fixture and procedural rendering must be sufficient to open the application.
2. **No bulk archive download.** Never download a full Gaia release, epoch table, spectrum collection or other all-sky/all-source archive for normal gameplay.
3. **Bound every query.** Every remote query must have a spatial/region predicate, a field projection, an explicit row or byte limit, a timeout and a cancellation path. Reject unbounded queries.
4. **Fetch only the required data tier.** Galaxy overview, navigation markers, target details and observation products are different workloads. Do not fetch observation-level data to draw a star point.
5. **Bound concurrency and queues.** A camera movement must not enqueue an unlimited number of requests. Cancel stale viewport requests and deduplicate overlapping tile requests.
6. **Never block the render/update thread.** Network I/O, decompression, parsing, indexing and disk writes run in bounded background workers. Results are sent back as completed chunks.
7. **Separate data count from render count.** Millions of catalogue records must not become millions of Bevy entities. Bulk stars are rendered through batched/GPU-instanced representations with level of detail (LOD); ECS entities are reserved for active, interactive objects.
8. **Preserve provenance.** Each imported or cached record/tile retains source, release/table, reference frame, coordinate epoch, units, licence/attribution and a content hash or source identifier.

## Four data tiers

| Tier | Purpose | Data strategy |
|---|---|---|
| 0 — Galaxy overview | Show the Milky Way at long range | Procedural structure plus compact density/colour summaries. No individual star records required. |
| 1 — Visible star field | Give nearby areas believable stellar detail | Load coarse, magnitude-limited spatial tiles for the current view and navigation volume. |
| 2 — Selected system | Inspect a star, system or destination | Fetch a small record set with astrometry, uncertainty, classification and identifiers. Cache locally. |
| 3 — Research/observation | Light curves, epoch astrometry, spectra and other deep products | Explicit user action for selected source(s) only. Separate request, visibly reported size, cancellable. |

The overview should not be built by downloading every star and hiding most of them. Use aggregated density tiles and deterministic procedural detail at distant levels. Replace aggregates with catalogue-backed records only as the view gets closer.

## Spatial query and tile strategy

- Use **3D spatial tiles** for the rendered/navigation world after positions and distances are available. A hierarchical octree or Morton-ordered 3D grid is a suitable starting point for frustum/radius queries and streaming.
- Use **HEALPix** where the source query is naturally a direction on the celestial sphere (for example, sky cones and all-sky survey partitions). HEALPix provides a hierarchical equal-area tessellation of the sphere; it is not, by itself, a complete 3D distance-aware index.
- Keep angular sky queries and physical 3D positions as distinct types. A right-ascension/declination pair without a distance must never be treated as a 3D star position.
- Request only the tile IDs intersecting the active view/navigation region, with a small prefetch margin. Evict tiles outside the working set using an LRU policy.
- Deduplicate requests by immutable tile identity: data release + source table + coordinate frame/epoch + selection parameters + tile key.
- Use compressed, versioned tile payloads with declared uncompressed size, record count and checksum. Reject payloads that exceed configured limits before allocating the full decoded buffer.
- Do not use a monolithic JSON file for production-scale catalogues. Keep the JSON fixture as a human-readable test/example asset only.

## Catalogue query rules

For catalogue services that support server-side query, request filtered results rather than copying an archive locally. Gaia's archive exposes TAP with ADQL and geometry functions such as `CIRCLE`, `DISTANCE`, `OVERLAPS` and `CONTAINS`.

A production query must:
- constrain the sky region or 3D volume;
- constrain brightness/quality and object class to what the current view needs;
- select only required columns (never `SELECT *`);
- use a strict row limit and bounded pages;
- include a stable source identifier for deduplication;
- carry release, units, reference frame and epoch metadata;
- expose truncation/overflow instead of silently pretending a partial result is complete.

Do not request epoch astrometry, epoch photometry, spectra or other observation-level products for every source. Those products belong to Tier 3 and are fetched only after the user selects a target and requests that information.

## Initial safety budgets

These are conservative **starting ceilings**, not benchmark claims. Keep them configurable and measure them before raising them.

| Resource | Initial ceiling |
|---|---:|
| Network transfer during startup | 0 bytes |
| Automatic background catalogue transfer per session | 64 MiB |
| Compressed tile payload | 4 MiB |
| Decoded tile payload | 16 MiB |
| Concurrent tile downloads | 2 |
| Queued tile requests | 8 |
| In-memory catalogue tile cache | 512 MiB |
| On-disk catalogue cache | 2 GiB |
| Interactive Bevy entities for catalogue objects | 10,000 |
| Visible bulk star points | 100,000, rendered in batches/instances |

When a budget is reached, stop automatic work and report what was deferred. Never silently expand a budget or start a full-catalogue download. An explicit user-initiated research export may use a separate export policy with a clear size estimate and confirmation.

## Background loading and cancellation

The eventual loader must use bounded, non-blocking background work:
- one bounded request queue and a small fixed worker/concurrency limit;
- request cancellation when the camera region changes or a tile is no longer needed;
- in-flight request coalescing so two systems requesting the same tile share one transfer;
- bounded decompression and parsing, with backpressure between network, decode, cache and render stages;
- timeout plus limited exponential backoff with jitter for transient errors;
- content hash/ETag validation and atomic cache writes;
- no retry loop for permanent errors, authentication failures or budget rejections;
- structured telemetry for bytes, rows, queue depth, decode time, cache hits/misses, cancellations, memory and visible instance count.

A stale request must not be allowed to repopulate the visible scene after a newer camera query has superseded it.

## Acceptance gates before real catalogue integration

- [ ] Launch in offline mode and prove zero network requests.
- [ ] A bounded region query returns a bounded number of rows and bytes.
- [ ] An intentionally oversized or unbounded query is rejected before transfer.
- [ ] Camera movement cancels stale requests and coalesces repeated tile requests.
- [ ] Network, decode and disk stages run off the Bevy update/render thread.
- [ ] Cache eviction respects both memory and disk ceilings.
- [ ] Bulk star rendering uses batching/instancing; entity count stays within budget.
- [ ] A selected-object detail request does not trigger a survey-wide download.
- [ ] Source, release, frame, epoch, units, licence and checksum are retained.
- [ ] Benchmarks record cold-start time, peak RSS, bytes transferred, decode latency, frame time and cache hit rate.

Until those gates pass, the native application remains an offline demonstration using its small fixture and procedural galaxy visuals. No live catalogue integration is implied.
