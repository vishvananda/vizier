//! Resource production carries a typed game-time lifetime independently of quantity.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ResourceLifetime {
    Step = 1,
    Phase = 2,
    Turn = 3,
}

impl ResourceLifetime {
    #[must_use]
    pub const fn tag(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Step),
            2 => Some(Self::Phase),
            3 => Some(Self::Turn),
            _ => None,
        }
    }
}
