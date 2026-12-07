/// Recipient-visible election of bargain's additional sacrifice cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BargainAvailability {
    Offered,
    Unavailable,
}
impl BargainAvailability {
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Offered)
    }
}
impl From<bool> for BargainAvailability {
    fn from(offered: bool) -> Self {
        if offered {
            Self::Offered
        } else {
            Self::Unavailable
        }
    }
}

/// Recipient-visible offer for the spell's optional buyback cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuybackAvailability {
    Offered,
    Unavailable,
}

impl BuybackAvailability {
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Offered)
    }
}

impl From<bool> for BuybackAvailability {
    fn from(value: bool) -> Self {
        if value {
            Self::Offered
        } else {
            Self::Unavailable
        }
    }
}

/// Whether the current recipient can complete a Phyrexian life payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhyrexianLifeAvailability {
    Unavailable,
    Available,
}
impl PhyrexianLifeAvailability {
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }
}
impl From<bool> for PhyrexianLifeAvailability {
    fn from(value: bool) -> Self {
        if value {
            Self::Available
        } else {
            Self::Unavailable
        }
    }
}
