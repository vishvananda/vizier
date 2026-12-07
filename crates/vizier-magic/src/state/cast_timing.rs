//! Whether the original cast incurred its conditional cleanup sacrifice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CastTiming {
    #[default]
    Sorcery,
    OutsideSorcery,
}
impl CastTiming {
    #[must_use]
    pub const fn is_outside(self) -> bool {
        match self {
            Self::Sorcery => false,
            Self::OutsideSorcery => true,
        }
    }
}
