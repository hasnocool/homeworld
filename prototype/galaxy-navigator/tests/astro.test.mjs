// astro.test.mjs — deterministic tests for astronomical coordinate and unit math.
import test from "node:test";
import assert from "node:assert/strict";
import {
  AU_PER_LIGHT_YEAR,
  equatorialDirection,
  equatorialToCartesian,
  lightYearsToAu,
  lightYearsToParsecs,
  parsecsToLightYears,
  transitYears,
  distance3d,
} from "../src/astro.js";

test("one light-year converts to approximately 63,241 AU", () => {
  assert.ok(Math.abs(AU_PER_LIGHT_YEAR - 63_241.077) < 0.001);
  assert.ok(Math.abs(lightYearsToAu(1) - AU_PER_LIGHT_YEAR) < 1e-9);
});

test("parsec and light-year conversions are inverses", () => {
  const ly = 4.37;
  assert.ok(Math.abs(parsecsToLightYears(lightYearsToParsecs(ly)) - ly) < 1e-12);
});

test("equatorial coordinate conversion respects the ICRS axis convention", () => {
  const x = equatorialToCartesian({ raDeg: 0, decDeg: 0, distanceLy: 4 });
  const y = equatorialToCartesian({ raDeg: 90, decDeg: 0, distanceLy: 4 });
  const z = equatorialToCartesian({ raDeg: 0, decDeg: 90, distanceLy: 4 });
  assert.ok(Math.abs(x.x - 4) < 1e-12 && Math.abs(x.y) < 1e-12 && Math.abs(x.z) < 1e-12);
  assert.ok(Math.abs(y.y - 4) < 1e-12 && Math.abs(y.x) < 1e-12 && Math.abs(y.z) < 1e-12);
  assert.ok(Math.abs(z.z - 4) < 1e-12 && Math.abs(z.x) < 1e-12 && Math.abs(z.y) < 1e-12);
});

test("equatorial direction is normalized", () => {
  const direction = equatorialDirection({ raDeg: 123.4, decDeg: -22.1 });
  assert.ok(Math.abs(Math.hypot(direction.x, direction.y, direction.z) - 1) < 1e-12);
});

test("3D distance is translation invariant", () => {
  const a = { x: 2, y: -4, z: 9 };
  const b = { x: -1, y: 0, z: 5 };
  assert.equal(distance3d(a, b), Math.sqrt(41));
});

test("constant-velocity transit time uses one light-year per year at c", () => {
  assert.equal(transitYears(4.37, 1), 4.37);
  assert.ok(Math.abs(transitYears(4.37, 0.05) - 87.4) < 1e-12);
});

test("invalid physical inputs are rejected", () => {
  assert.throws(() => lightYearsToAu(Number.NaN), TypeError);
  assert.throws(() => equatorialToCartesian({ raDeg: 10, decDeg: 91, distanceLy: 1 }), RangeError);
  assert.throws(() => equatorialToCartesian({ raDeg: 10, decDeg: 0, distanceLy: -1 }), RangeError);
  assert.throws(() => transitYears(1, 0), RangeError);
  assert.throws(() => transitYears(1, 1.1), RangeError);
});
