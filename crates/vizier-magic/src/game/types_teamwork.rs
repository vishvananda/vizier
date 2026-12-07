#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamworkAvailability {
    Offered,
    BeforeTargets,
    Unavailable,
}
impl TeamworkAvailability {
    #[must_use]
    pub const fn tag(self) -> u32 {
        match self {
            Self::Unavailable => 0,
            Self::Offered => 1,
            Self::BeforeTargets => 2,
        }
    }
    #[must_use]
    pub const fn precedes_targets(self) -> bool {
        matches!(self, Self::BeforeTargets)
    }
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Offered | Self::BeforeTargets)
    }
}
impl From<bool> for TeamworkAvailability {
    fn from(offered: bool) -> Self {
        if offered {
            Self::Offered
        } else {
            Self::Unavailable
        }
    }
}
