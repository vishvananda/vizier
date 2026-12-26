#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextWordDomain {
    BasicLandType,
    Color,
    /// "One color word with another or one basic land type with another":
    /// the chooser takes the family as the effect resolves.
    ColorOrBasicLandType,
}

impl TextWordDomain {
    /// The program operand of a text change is the domain number with this
    /// bit added if the change ends this turn.
    pub const ENDS_THIS_TURN: i64 = 4;

    /// Whether a substitution of the given family answers this request.
    #[must_use]
    pub fn admits(self, family: Self) -> bool {
        self == family || self == Self::ColorOrBasicLandType
    }
}
