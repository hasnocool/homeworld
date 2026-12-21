# Galactic Navigator — 3D prototype

A clean-room browser prototype demonstrating a navigable 3D neighbourhood of nearby stars, astronomical distance readouts, pulsar bearing references and a time-compressed vessel transit model.

![Galactic Navigator concept render](./preview.svg)

## Run

Requirements: modern browser with WebGL, Python 3 and Node.js 22+ for tests. The renderer loads Three.js 0.170.0 from jsDelivr, so an internet connection is required for the 3D dependency.

From this directory run ./run-local.sh, then open http://127.0.0.1:8080. Run the math suite with npm test. No npm install is required.

## Controls

- Drag to orbit; scroll to zoom; click a star to select it.
- Select a destination from the left panel, then press Set Course.
- Initiate Burn to move the vessel along a constant-velocity path.
- Cruise velocity is shown as a fraction of light speed.
- Time compression advances simulation time faster; it does not change the physical distance or calculated transit duration.
- Reference Grid toggles the display grid and ICRS-oriented axes.

## Scientific status

The included star coordinates and distances are approximate, hand-curated demonstration fixtures. They are not a Gaia DR4/DR3 catalogue export and are not propagated to a common observation epoch. The data must be replaced with validated catalogue records and source identifiers before scientific use.

Pulsar markers show approximate sky directions on a schematic display shell. The shell has no physical distance meaning. This app does not ingest X-ray observations, pulsar timing ephemerides or calculate an XNAV position fix.

Flight currently uses constant speed. Acceleration, braking, propellant, gravitational dynamics, relativistic effects and light-time corrections are future work. The visual star size is exaggerated and is not a stellar-radius scale.

## Architecture

- src/astro.js: unit conversions and coordinate transformations.
- src/main.js: Three.js scene, object selection, ship animation and controls.
- data/local-neighbourhood.json: explicit demonstration fixture with provenance warnings.
- tests/astro.test.mjs: deterministic coordinate, unit and transit tests.
- docs/architecture.md: coordinate, navigation and flight contracts.

## Clean-room boundary

This prototype is newly authored and does not copy Homeworld source code or assets. The original Homeworld source in the parent repository has a separate restrictive licence. Do not copy its code, artwork, sound, levels or other assets into this prototype or distribute a derivative without first resolving the applicable rights. Keep the astronomical prototype independently buildable.
