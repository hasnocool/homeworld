// astro.rs — typed astronomical units and ICRS-like coordinate conversion.
use std::ops::{Add, Sub};

pub const AU_PER_LIGHT_YEAR: f64 = 63_241.07708426628;
pub const LIGHT_YEARS_PER_PARSEC: f64 = 3.261563777;

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct LightYears(pub f64);
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct AstronomicalUnits(pub f64);
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Parsecs(pub f64);

impl LightYears {
    pub fn to_au(self) -> AstronomicalUnits { AstronomicalUnits(self.0 * AU_PER_LIGHT_YEAR) }
    pub fn to_parsecs(self) -> Parsecs { Parsecs(self.0 / LIGHT_YEARS_PER_PARSEC) }
    pub fn transit_years(self, velocity_c: f64) -> Result<f64, &'static str> {
        if !self.0.is_finite() || self.0 < 0.0 { return Err("distance must be finite and non-negative"); }
        if !velocity_c.is_finite() || velocity_c <= 0.0 || velocity_c > 1.0 { return Err("demo velocity must be in (0, 1] c"); }
        Ok(self.0 / velocity_c)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionLy { pub x: f64, pub y: f64, pub z: f64 }

impl PositionLy {
    pub const ORIGIN: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    pub fn from_equatorial(ra_deg: f64, dec_deg: f64, distance: LightYears) -> Result<Self, &'static str> {
        if !ra_deg.is_finite() || !dec_deg.is_finite() || !distance.0.is_finite() { return Err("coordinates and distance must be finite"); }
        if !(-90.0..=90.0).contains(&dec_deg) || distance.0 < 0.0 { return Err("declination must be [-90, 90] and distance non-negative"); }
        let ra = ra_deg.to_radians();
        let dec = dec_deg.to_radians();
        let radius = dec.cos() * distance.0;
        Ok(Self { x: radius * ra.cos(), y: radius * ra.sin(), z: dec.sin() * distance.0 })
    }

    pub fn distance_to(self, other: Self) -> LightYears {
        let dx = self.x - other.x; let dy = self.y - other.y; let dz = self.z - other.z;
        LightYears((dx * dx + dy * dy + dz * dz).sqrt())
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self { x: self.x + (other.x-self.x)*t, y: self.y + (other.y-self.y)*t, z: self.z + (other.z-self.z)*t }
    }
}

impl Add for PositionLy {
    type Output = Self;
    fn add(self, rhs: Self) -> Self { Self { x:self.x+rhs.x, y:self.y+rhs.y, z:self.z+rhs.z } }
}
impl Sub for PositionLy {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self { Self { x:self.x-rhs.x, y:self.y-rhs.y, z:self.z-rhs.z } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn light_year_converts_to_au_and_parsecs() {
        let one=LightYears(1.0);
        assert!((one.to_au().0-63_241.07708426628).abs()<1e-9);
        assert!((one.to_parsecs().0-0.3066013938).abs()<1e-8);
    }
    #[test] fn equatorial_axes_are_right_handed_and_correct() {
        let x=PositionLy::from_equatorial(0.0,0.0,LightYears(4.0)).unwrap();
        let y=PositionLy::from_equatorial(90.0,0.0,LightYears(4.0)).unwrap();
        let z=PositionLy::from_equatorial(0.0,90.0,LightYears(4.0)).unwrap();
        assert!((x.x-4.0).abs()<1e-12 && x.y.abs()<1e-12);
        assert!((y.y-4.0).abs()<1e-12 && y.x.abs()<1e-12);
        assert!((z.z-4.0).abs()<1e-12);
    }
    #[test] fn transit_time_is_distance_divided_by_fraction_of_c() {
        assert!((LightYears(4.37).transit_years(0.05).unwrap()-87.4).abs()<1e-10);
        assert!(LightYears(1.0).transit_years(0.0).is_err());
        assert!(LightYears(1.0).transit_years(1.01).is_err());
    }
    #[test] fn invalid_declination_is_rejected() {
        assert!(PositionLy::from_equatorial(0.0,91.0,LightYears(1.0)).is_err());
    }
}
