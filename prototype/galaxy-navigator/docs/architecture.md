# Prototype architecture and simulation boundaries

## Current runtime

The browser prototype has three concerns:

1. astro.js owns pure unit conversions and equatorial-to-Cartesian transformations.
2. local-neighbourhood.json owns the demo fixture and its provenance warnings.
3. main.js owns presentation, selection, user input and the illustrative constant-speed animation.

The renderer treats one world unit as one light-year. Displayed AU and parsec values are derived from the same stored light-year distance. The current coordinate fixture is an equatorial direction plus approximate distance, not a complete astrometric solution.

## Coordinate contract

The demo axes are:

- +X: right ascension 0 degrees, declination 0 degrees.
- +Y: right ascension 90 degrees, declination 0 degrees.
- +Z: north celestial pole.

The conversion is x = d cos(dec) cos(ra), y = d cos(dec) sin(ra), z = d sin(dec). Angles are converted from degrees to radians before trigonometric evaluation. Future coordinate types must distinguish direction-only values, barycentric positions, heliocentric positions and local star-system positions. Do not treat a right-ascension/declination pair as a 3D point without a range or distance.

## Navigation contract

Pulsars are drawn as direction vectors ending on a fixed visualization shell. The shell radius is a rendering convenience and has no physical meaning. The XNAV label is conceptual only. A real estimator must ingest pulsar timing ephemerides, observation time tags, detector noise, spacecraft clock state, reference-frame transforms and measurement uncertainty before it can claim a navigation solution.

## Flight contract

The current flight animation uses constant-velocity transit: transit years = distance in light-years / speed as a fraction of c. Time compression changes how quickly simulation time advances relative to wall-clock time; it does not alter the physical transit calculation. Acceleration, deceleration, gravity, relativistic dynamics, navigation uncertainty and multi-body interactions are not yet implemented.

## Next design boundary

The next major change should be a separate Rust astro-core crate with strongly typed units and reference frames. Renderer data should be an immutable snapshot produced by the simulation layer. The renderer must not become the source of truth for astronomical state.
