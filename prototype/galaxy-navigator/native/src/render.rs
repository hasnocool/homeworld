// render.rs — star LOD decisions and compact instance-buffer preparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarLod {
    High,
    Medium,
    Low,
    Culled,
}

impl StarLod {
    pub fn scale(self) -> f32 {
        match self {
            Self::High => 1.0,
            Self::Medium => 0.72,
            Self::Low => 0.42,
            Self::Culled => 0.0,
        }
    }

    pub fn batch_index(self) -> Option<usize> {
        match self {
            Self::High => Some(0),
            Self::Medium => Some(1),
            Self::Low => Some(2),
            Self::Culled => None,
        }
    }
}

pub fn lod_for_distance(distance_ly: f64) -> StarLod {
    if !distance_ly.is_finite() || distance_ly < 0.0 {
        return StarLod::Culled;
    }
    match distance_ly {
        d if d < 12.0 => StarLod::High,
        d if d < 80.0 => StarLod::Medium,
        d if d < 500.0 => StarLod::Low,
        _ => StarLod::Culled,
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarInstance {
    pub position: [f32; 3],
    pub radius: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Default)]
pub struct StarInstanceBatches {
    pub high: Vec<StarInstance>,
    pub medium: Vec<StarInstance>,
    pub low: Vec<StarInstance>,
}

impl StarInstanceBatches {
    pub fn push(&mut self, distance_ly: f64, instance: StarInstance) {
        match lod_for_distance(distance_ly) {
            StarLod::High => self.high.push(instance),
            StarLod::Medium => self.medium.push(instance),
            StarLod::Low => self.low.push(instance),
            StarLod::Culled => {}
        }
    }

    pub fn visible_count(&self) -> usize {
        self.high.len() + self.medium.len() + self.low.len()
    }

    pub fn estimated_gpu_bytes(&self) -> usize {
        self.visible_count() * std::mem::size_of::<StarInstance>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> StarInstance {
        StarInstance { position: [0.0; 3], radius: 1.0, color: [1.0; 4] }
    }

    #[test]
    fn distance_lod_boundaries_are_deterministic() {
        assert_eq!(lod_for_distance(0.0), StarLod::High);
        assert_eq!(lod_for_distance(12.0), StarLod::Medium);
        assert_eq!(lod_for_distance(80.0), StarLod::Low);
        assert_eq!(lod_for_distance(500.0), StarLod::Culled);
        assert_eq!(lod_for_distance(f64::NAN), StarLod::Culled);
    }

    #[test]
    fn instance_batches_exclude_distant_stars() {
        let mut batches = StarInstanceBatches::default();
        batches.push(2.0, instance());
        batches.push(50.0, instance());
        batches.push(200.0, instance());
        batches.push(900.0, instance());
        assert_eq!(batches.visible_count(), 3);
        assert_eq!(batches.high.len(), 1);
        assert_eq!(batches.medium.len(), 1);
        assert_eq!(batches.low.len(), 1);
        assert_eq!(batches.estimated_gpu_bytes(), 3 * std::mem::size_of::<StarInstance>());
    }
}
