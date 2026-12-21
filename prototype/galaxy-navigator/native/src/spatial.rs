// spatial.rs — bounded 3D Morton tile index for physical stellar positions.
use crate::astro::PositionLy;
use std::collections::HashMap;

pub const MAX_MORTON_LEVEL: u8 = 21;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds3 {
    pub min: PositionLy,
    pub max: PositionLy,
}

impl Bounds3 {
    pub fn new(min: PositionLy, max: PositionLy) -> Result<Self, SpatialError> {
        if ![min.x, min.y, min.z, max.x, max.y, max.z].iter().all(|v| v.is_finite()) {
            return Err(SpatialError::InvalidBounds);
        }
        if min.x >= max.x || min.y >= max.y || min.z >= max.z {
            return Err(SpatialError::InvalidBounds);
        }
        Ok(Self { min, max })
    }

    fn coordinates(self, position: PositionLy, level: u8) -> Option<[u32; 3]> {
        Some([
            quantize(position.x, self.min.x, self.max.x, level)?,
            quantize(position.y, self.min.y, self.max.y, level)?,
            quantize(position.z, self.min.z, self.max.z, level)?,
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub level: u8,
    pub morton: u64,
}

impl TileKey {
    pub fn from_coordinates(level: u8, x: u32, y: u32, z: u32) -> Result<Self, SpatialError> {
        if level > MAX_MORTON_LEVEL {
            return Err(SpatialError::UnsupportedLevel(level));
        }
        let limit = 1_u32 << level;
        if x >= limit || y >= limit || z >= limit {
            return Err(SpatialError::CoordinateOutOfRange);
        }
        Ok(Self { level, morton: encode_morton(x, y, z, level) })
    }

    pub fn coordinates(self) -> Result<[u32; 3], SpatialError> {
        if self.level > MAX_MORTON_LEVEL {
            return Err(SpatialError::UnsupportedLevel(self.level));
        }
        if self.morton >= (1_u64 << (u32::from(self.level) * 3)) {
            return Err(SpatialError::MortonOutOfRange);
        }
        Ok(decode_morton(self.morton, self.level))
    }

    pub fn for_position(bounds: Bounds3, level: u8, position: PositionLy) -> Result<Self, SpatialError> {
        if level > MAX_MORTON_LEVEL {
            return Err(SpatialError::UnsupportedLevel(level));
        }
        let [x, y, z] = bounds.coordinates(position, level).ok_or(SpatialError::OutsideBounds)?;
        Self::from_coordinates(level, x, y, z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpatialError {
    InvalidBounds,
    UnsupportedLevel(u8),
    CoordinateOutOfRange,
    OutsideBounds,
    InvalidQuery,
    MortonOutOfRange,
    QueryTooLarge { candidate_tiles: u64, maximum: u64 },
}

#[derive(Debug)]
pub struct SpatialTileIndex<T> {
    bounds: Bounds3,
    level: u8,
    tiles: HashMap<TileKey, Vec<(PositionLy, T)>>,
    records: usize,
}

impl<T> SpatialTileIndex<T> {
    pub fn new(bounds: Bounds3, level: u8) -> Result<Self, SpatialError> {
        if level > MAX_MORTON_LEVEL {
            return Err(SpatialError::UnsupportedLevel(level));
        }
        Ok(Self { bounds, level, tiles: HashMap::new(), records: 0 })
    }

    pub fn insert(&mut self, position: PositionLy, value: T) -> Result<TileKey, SpatialError> {
        let key = TileKey::for_position(self.bounds, self.level, position)?;
        self.tiles.entry(key).or_default().push((position, value));
        self.records += 1;
        Ok(key)
    }

    pub fn len(&self) -> usize { self.records }
    pub fn is_empty(&self) -> bool { self.records == 0 }
    pub fn tile_count(&self) -> usize { self.tiles.len() }

    pub fn query_radius<'a>(
        &'a self,
        center: PositionLy,
        radius: f64,
        maximum_candidate_tiles: u64,
    ) -> Result<Vec<&'a T>, SpatialError> {
        if !radius.is_finite() || radius < 0.0
            || !center.x.is_finite() || !center.y.is_finite() || !center.z.is_finite() {
            return Err(SpatialError::InvalidQuery);
        }
        let ranges = [
            axis_range(center.x - radius, center.x + radius, self.bounds.min.x, self.bounds.max.x, self.level),
            axis_range(center.y - radius, center.y + radius, self.bounds.min.y, self.bounds.max.y, self.level),
            axis_range(center.z - radius, center.z + radius, self.bounds.min.z, self.bounds.max.z, self.level),
        ];
        let [Some((x0, x1)), Some((y0, y1)), Some((z0, z1))] = ranges else {
            return Ok(Vec::new());
        };
        let nx = u64::from(x1 - x0 + 1);
        let ny = u64::from(y1 - y0 + 1);
        let nz = u64::from(z1 - z0 + 1);
        let candidate_tiles = nx.saturating_mul(ny).saturating_mul(nz);
        if candidate_tiles > maximum_candidate_tiles {
            return Err(SpatialError::QueryTooLarge { candidate_tiles, maximum: maximum_candidate_tiles });
        }

        let radius_squared = radius * radius;
        let mut matches = Vec::new();
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let key = TileKey::from_coordinates(self.level, x, y, z)?;
                    if let Some(records) = self.tiles.get(&key) {
                        for (position, value) in records {
                            let dx = position.x - center.x;
                            let dy = position.y - center.y;
                            let dz = position.z - center.z;
                            if dx * dx + dy * dy + dz * dz <= radius_squared {
                                matches.push(value);
                            }
                        }
                    }
                }
            }
        }
        Ok(matches)
    }
}

fn quantize(value: f64, min: f64, max: f64, level: u8) -> Option<u32> {
    if !value.is_finite() || value < min || value > max { return None; }
    let count = 1_u32 << level;
    let normalized = ((value - min) / (max - min)).clamp(0.0, 1.0);
    Some(((normalized * f64::from(count)).floor() as u32).min(count - 1))
}

fn axis_range(query_min: f64, query_max: f64, bounds_min: f64, bounds_max: f64, level: u8) -> Option<(u32, u32)> {
    if query_max < bounds_min || query_min > bounds_max { return None; }
    let count = 1_u32 << level;
    let low = query_min.max(bounds_min);
    let high = query_max.min(bounds_max);
    let start = (((low - bounds_min) / (bounds_max - bounds_min)) * f64::from(count)).floor() as u32;
    let end = (((high - bounds_min) / (bounds_max - bounds_min)) * f64::from(count)).floor() as u32;
    Some((start.min(count - 1), end.min(count - 1)))
}

fn encode_morton(x: u32, y: u32, z: u32, level: u8) -> u64 {
    let mut result = 0_u64;
    for bit in 0..level {
        let shift = u32::from(bit) * 3;
        result |= u64::from((x >> bit) & 1) << shift;
        result |= u64::from((y >> bit) & 1) << (shift + 1);
        result |= u64::from((z >> bit) & 1) << (shift + 2);
    }
    result
}

fn decode_morton(code: u64, level: u8) -> [u32; 3] {
    let mut coordinates = [0_u32; 3];
    for bit in 0..level {
        let shift = u32::from(bit) * 3;
        for (axis, coordinate) in coordinates.iter_mut().enumerate() {
            *coordinate |= (((code >> (shift + axis as u32)) & 1) as u32) << bit;
        }
    }
    coordinates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds3 {
        Bounds3::new(PositionLy { x: -100.0, y: -100.0, z: -100.0 }, PositionLy { x: 100.0, y: 100.0, z: 100.0 }).unwrap()
    }

    #[test]
    fn morton_round_trips_coordinates_at_all_supported_levels() {
        for level in 0..=MAX_MORTON_LEVEL {
            let limit = (1_u32 << level).saturating_sub(1);
            let expected = [limit / 3, limit / 2, limit];
            let key = TileKey::from_coordinates(level, expected[0], expected[1], expected[2]).unwrap();
            assert_eq!(key.coordinates().unwrap(), expected);
        }
    }

    #[test]
    fn position_on_max_boundary_maps_to_last_tile() {
        let key = TileKey::for_position(bounds(), 8, PositionLy { x: 100.0, y: 100.0, z: 100.0 }).unwrap();
        assert_eq!(key.coordinates().unwrap(), [255, 255, 255]);
    }

    #[test]
    fn radius_query_returns_only_points_inside_sphere() {
        let mut index = SpatialTileIndex::new(bounds(), 6).unwrap();
        index.insert(PositionLy { x: 0.0, y: 0.0, z: 0.0 }, "origin").unwrap();
        index.insert(PositionLy { x: 3.0, y: 4.0, z: 0.0 }, "edge").unwrap();
        index.insert(PositionLy { x: 8.0, y: 0.0, z: 0.0 }, "outside").unwrap();
        let matches = index.query_radius(PositionLy::ORIGIN, 5.0, 10_000).unwrap();
        assert_eq!(matches.len(), 2);
        assert!(matches.contains(&&"origin") && matches.contains(&&"edge"));
    }

    #[test]
    fn query_rejects_unbounded_candidate_work() {
        let index: SpatialTileIndex<&str> = SpatialTileIndex::new(bounds(), 8).unwrap();
        assert!(matches!(
            index.query_radius(PositionLy::ORIGIN, 90.0, 100),
            Err(SpatialError::QueryTooLarge { .. })
        ));
    }

    #[test]
    fn invalid_positions_and_levels_are_rejected() {
        assert_eq!(TileKey::for_position(bounds(), 2, PositionLy { x: 101.0, y: 0.0, z: 0.0 }), Err(SpatialError::OutsideBounds));
        assert_eq!(TileKey::from_coordinates(22, 0, 0, 0), Err(SpatialError::UnsupportedLevel(22)));
    }
}
