#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BasicLandTypeScaledEffect {
    LifeGain { per_type: i64 },
    DrawCards { per_type: i64 },
}
