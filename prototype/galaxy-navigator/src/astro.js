// astro.js — astronomical unit conversions and ICRS direction helpers.
export const AU_METERS = 149_597_870_700;
export const LIGHT_YEAR_METERS = 9_460_730_472_580_800;
export const PARSEC_METERS = 30_856_775_814_913_672;
export const AU_PER_LIGHT_YEAR = LIGHT_YEAR_METERS / AU_METERS;
export const LIGHT_YEARS_PER_PARSEC = PARSEC_METERS / LIGHT_YEAR_METERS;
export const SECONDS_PER_JULIAN_YEAR = 31_557_600;

const finite = (value, name) => {
  if (!Number.isFinite(value)) throw new TypeError(name + " must be a finite number");
  return value;
};

export function lightYearsToAu(lightYears) {
  return finite(lightYears, "lightYears") * AU_PER_LIGHT_YEAR;
}

export function lightYearsToParsecs(lightYears) {
  return finite(lightYears, "lightYears") / LIGHT_YEARS_PER_PARSEC;
}

export function parsecsToLightYears(parsecs) {
  return finite(parsecs, "parsecs") * LIGHT_YEARS_PER_PARSEC;
}

export function equatorialToCartesian({ raDeg, decDeg, distanceLy }) {
  finite(raDeg, "raDeg");
  finite(decDeg, "decDeg");
  finite(distanceLy, "distanceLy");
  if (decDeg < -90 || decDeg > 90) throw new RangeError("decDeg must be between -90 and +90 degrees");
  if (distanceLy < 0) throw new RangeError("distanceLy cannot be negative");

  const ra = (raDeg * Math.PI) / 180;
  const dec = (decDeg * Math.PI) / 180;
  const cosDec = Math.cos(dec);
  return {
    x: distanceLy * cosDec * Math.cos(ra),
    y: distanceLy * cosDec * Math.sin(ra),
    z: distanceLy * Math.sin(dec),
  };
}

export function equatorialDirection({ raDeg, decDeg }) {
  return equatorialToCartesian({ raDeg, decDeg, distanceLy: 1 });
}

export function distance3d(a, b = { x: 0, y: 0, z: 0 }) {
  finite(a.x, "a.x"); finite(a.y, "a.y"); finite(a.z, "a.z");
  finite(b.x, "b.x"); finite(b.y, "b.y"); finite(b.z, "b.z");
  return Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z);
}

export function transitYears(distanceLy, speedFractionOfC) {
  finite(distanceLy, "distanceLy");
  finite(speedFractionOfC, "speedFractionOfC");
  if (distanceLy < 0) throw new RangeError("distanceLy cannot be negative");
  if (speedFractionOfC <= 0 || speedFractionOfC > 1) {
    throw new RangeError("speedFractionOfC must be greater than zero and no greater than one");
  }
  return distanceLy / speedFractionOfC;
}

export function formatDistance(lightYears) {
  if (lightYears === 0) return "0 AU";
  if (lightYears < 0.01) return lightYearsToAu(lightYears).toLocaleString("en-US", { maximumFractionDigits: 1 }) + " AU";
  if (lightYears < 100) return lightYears.toFixed(2) + " ly";
  return lightYears.toFixed(1) + " ly";
}
