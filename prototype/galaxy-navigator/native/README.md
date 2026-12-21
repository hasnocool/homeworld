# Galactic Navigator — native Bevy prototype

This is the primary native 3D demonstration. The sibling browser/Three.js prototype remains available as a visual reference and is not being removed.

## Requirements
- Current stable Rust toolchain compatible with Bevy 0.20.1.
- Linux graphics/window dependencies required by Bevy's winit backend.
- A working supported graphics driver.

## Run
From this directory: cargo run --release
For development: cargo run
Run astronomy tests: cargo test

## Controls
- Arrow keys: orbit the camera around the vessel.
- Plus/minus: zoom.
- Click a star: select it and set it as destination.
- Space: initiate burn, or pause/resume active flight.
- 1: real-time clock; 2: 10,000x; 3: 1,000,000x; 4: 100,000,000x.

## Implemented
- Native Bevy 3D star field loaded from the shared JSON fixture.
- Selectable star markers and a live vessel position.
- Pulsar bearing markers on a non-physical visualization shell.
- Equatorial direction-to-Cartesian conversion.
- Light-year, AU and parsec readouts.
- Constant-velocity transit and simulation time compression.
- Native HUD, route guide, coordinate grid and camera controls.

## Scientific and simulation limitations
The fixture is approximate demonstration data, not a Gaia catalogue export. Pulsar markers are schematic bearings, not physical distances or an XNAV solution. Flight is constant velocity; acceleration, braking, gravity, relativistic dynamics, uncertainty propagation and navigation filters remain future work. Authoritative simulation coordinates are f64; Bevy rendering transforms are f32. This is a local-neighbourhood demo, not a full Milky Way renderer.

## Architecture and licensing
Astronomical calculations are independent of the renderer. Bevy visualizes simulation state; it is not the source of truth. The native prototype is clean-room code and does not copy legacy Homeworld code or assets. The legacy source has a restrictive licence; do not assume commercial redistribution rights.
