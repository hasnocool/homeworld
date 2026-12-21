# Homeworld — Galactic Navigator

A clean-room effort to build a physically scaled, navigable Milky Way with astronomical reference data, interstellar flight and Homeworld-inspired fleet command.

## Primary demonstration: native Rust + Bevy

The native desktop application is in [prototype/galaxy-navigator/native](prototype/galaxy-navigator/native/). It renders the local stellar-neighbourhood fixture in a native 3D window, supports star selection, pulsar bearing markers, a moving vessel, camera orbit/zoom, route visualization and time-compressed interstellar transit.

Run it with a current stable Rust toolchain:

\`\`\`bash
cd prototype/galaxy-navigator/native
cargo run --release
\`\`\`

See the [native prototype guide](prototype/galaxy-navigator/native/README.md) for controls and requirements.

## Astronomical data efficiency

The application starts offline and does not download a full astronomical catalogue. The native renderer uses shared mesh/material handles for GPU instancing and distance-based geometry LOD; interactive catalogue entities are capped. Optional selected-region tiles use a bounded asynchronous loader, Zstandard decompression limits, transfer budgets and local caches. A tile request is explicitly user-triggered. The initial tile mapping uses a documented fixed 200,000-LY coordinate cube at Morton level 12. Gaia DR4 is approximately 400 TB as a complete release; future provider integration must use bounded spatial queries, not bulk downloads. See the [data delivery and performance policy](prototype/galaxy-navigator/docs/data-delivery-and-performance.md).

Run the deterministic CPU benchmark from the native directory with \`cargo run --release --bin pipeline-bench\`. The headless benchmark reports no GPU frame time; the windowed app emits runtime frame-time telemetry.

## Retained browser reference

The Three.js/WebGL implementation remains available at [prototype/galaxy-navigator](prototype/galaxy-navigator/). It is retained as a secondary visual/interaction reference, not the primary application. Run it with Node.js 22+ and Python 3: cd into that directory and run ./run-local.sh, then open http://127.0.0.1:8080. The browser renderer loads Three.js from jsDelivr.

Run browser calculation tests with npm test from the browser prototype directory.

## Scientific accuracy

The bundled star values are approximate demonstration fixtures, not a Gaia DR4/DR3 export. Pulsar markers show approximate sky directions on a schematic shell; neither implementation calculates an XNAV fix. The native Rust core uses f64 positions for authoritative local simulation state, while Bevy render transforms use f32. Flight currently uses constant velocity and time compression.

## Clean-room and licensing boundary

The legacy Homeworld source tree is retained as a separate historical/reference component. The new Galactic Navigator implementations are independently authored and do not copy Homeworld code or assets. The legacy source's license.txt is restrictive; do not assume that source, artwork, sound, levels or other assets can be used in a commercial derivative. Resolve rights before incorporating any legacy material.


## Target-GPU profiling

The native application includes a deterministic 10,000-star renderer stress mode and a desktop capture script. Run `prototype/galaxy-navigator/native/profile-gpu.sh` from a real Linux desktop session to collect hardware/driver metadata, process memory, application frame timing and GPU telemetry. The optional self-hosted GitHub GPU workflow is manual-dispatch only; see the [native profiling guide](prototype/galaxy-navigator/native/README.md).
