# Galactic Navigator architecture and simulation boundaries

## Runtime implementations

The project now has two deliberately separate renderers:

1. Native Rust + Bevy under native/ is the primary desktop application.
2. Three.js/WebGL under the parent prototype directory is a retained browser reference and visual comparison target.

Both read the shared demonstration fixture at data/local-neighbourhood.json. The browser implementation is not a runtime dependency of the native application.

## Native architecture

- native/src/astro.rs owns typed distance units and f64 equatorial-to-Cartesian calculations.
- native/src/main.rs owns Bevy scene entities, input, camera, HUD and the demonstration flight loop.
- native/Cargo.toml pins the Bevy dependency line at 0.20.1.
- data/local-neighbourhood.json owns the approximate demonstration stars and pulsar bearing directions.

The simulation keeps authoritative local positions in f64. Bevy render transforms are f32, so the renderer is a visualization layer rather than the authoritative astronomical state store.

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

The bundled fixture is hand-curated approximate demonstration data. It is not a Gaia DR3/DR4 export, is not epoch-propagated and does not include full astrometric covariance. Replace it with validated catalogue records, source identifiers, units, reference frame, epoch and uncertainty before scientific use.

## Clean-room and licensing boundary

All Galactic Navigator code is independently authored. The original Homeworld source and assets remain separate and have a restrictive licence. Do not copy or redistribute legacy code, artwork, sound, levels or other assets without resolving the applicable rights.
