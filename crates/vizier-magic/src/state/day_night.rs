/// The designation belongs to the game, including while no bound permanent exists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum DayNight {
    #[default]
    Neither = 0,
    Day = 1,
    Night = 2,
}

impl DayNight {
    /// CR 730.2: only spells cast by the previous active player count.
    #[must_use]
    pub const fn next_untap(self, spells: i64) -> Self {
        match (self, spells) {
            (Self::Day, 0) => Self::Night,
            (Self::Night, 2..) => Self::Day,
            _ => self,
        }
    }
}
