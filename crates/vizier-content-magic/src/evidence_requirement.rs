//! Magic collect-evidence thresholds, locked during spell announcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceRequirement {
    Fixed(u16),
    /// Count each targeted permanent once, even across multiple target groups.
    TargetManaValue,
}

impl EvidenceRequirement {
    pub(crate) fn cost_text(self) -> String {
        match self {
            Self::Fixed(n) => format!("collect evidence {n}"),
            Self::TargetManaValue => "collect evidence X, where X is the total mana value of the permanents this spell targets".to_owned(),
        }
    }
}
