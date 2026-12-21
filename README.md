# Homeworld — Galactic Navigator

A clean-room effort to build a physically scaled, navigable Milky Way with astronomical reference data, interstellar flight and Homeworld-inspired fleet command.

## First working example

The initial browser prototype is in [prototype/galaxy-navigator](prototype/galaxy-navigator/). It includes a 3D local-star scene, AU/parsec/light-year conversions, selectable stars, a time-compressed vessel transit demonstration and schematic pulsar bearing markers.

![Galactic Navigator concept render](prototype/galaxy-navigator/preview.svg)

Run it with Node.js 22+ and Python 3: from the repository root, run cd prototype/galaxy-navigator && ./run-local.sh, then open http://127.0.0.1:8080. The 3D view loads Three.js 0.170.0 from jsDelivr.

Run the deterministic calculation tests with cd prototype/galaxy-navigator && npm test.

## Scientific accuracy

The bundled star values are approximate demonstration fixtures, not a Gaia DR4/DR3 export. The pulsar markers show approximate sky directions on a schematic shell; this prototype does not implement X-ray pulse timing or calculate an XNAV fix. Flight currently uses constant velocity and time compression. These boundaries are called out in the application and prototype documentation.

## Clean-room and licensing boundary

The legacy Homeworld source tree is retained as a separate historical/reference component. The new Galactic Navigator prototype is independently authored and does not copy Homeworld code or assets. The legacy source's license.txt is restrictive; do not assume that source, artwork, sound, levels or other assets can be used in a commercial derivative. Resolve the rights position before incorporating any legacy material.

See prototype documentation and architecture notes in prototype/galaxy-navigator/.
