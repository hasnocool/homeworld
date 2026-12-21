# Galactic Navigator — browser reference prototype

This is the retained Three.js/WebGL reference implementation. The primary application is now the native Rust + Bevy desktop prototype in the sibling native/ directory.

## Run
Requirements: modern browser with WebGL, Python 3 and Node.js 22+ for tests. Run ./run-local.sh, then open http://127.0.0.1:8080. Three.js 0.170.0 is loaded from jsDelivr. Run math tests with npm test.

## Controls
- Drag to orbit; scroll to zoom; click a star to select it.
- Select a destination and press Set Course.
- Initiate Burn to move the vessel along a constant-velocity path.
- Time compression changes simulation time relative to wall-clock time.

## Scientific status
Star coordinates are approximate demonstration fixtures, not a Gaia catalogue export. Pulsar markers are schematic directions on a visualization shell, not physical ranges or an XNAV fix. Flight is constant velocity and does not yet implement acceleration, braking, gravity or relativistic dynamics.

## Role in the project
Keep this browser version working as a comparison target for visuals and interaction experiments. New simulation logic should be implemented in the Rust core and mirrored here only when useful for comparison. Do not make WebGL the dependency of the native application.

## Clean-room boundary
This prototype does not copy legacy Homeworld source code or assets. The original source tree has a restrictive licence; resolve rights before using legacy code or assets in a derivative.
