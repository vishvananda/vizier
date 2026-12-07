//! Magic's quantity and reduction policy for shared cost arithmetic.

use super::{GameInt, ManaRequirement};

impl vizier_engine::cost::ResourceRequirement for ManaRequirement {
    fn amount(&self) -> GameInt {
        match *self {
            Self::Generic(amount)
            | Self::Colored(_, amount)
            | Self::Hybrid(_, _, amount)
            | Self::Colorless(amount)
            | Self::Snow(amount) => amount,
        }
    }

    fn with_amount(self, amount: GameInt) -> Self {
        match self {
            Self::Generic(_) => Self::Generic(amount),
            Self::Colored(color, _) => Self::Colored(color, amount),
            Self::Hybrid(first, second, _) => Self::Hybrid(first, second, amount),
            Self::Colorless(_) => Self::Colorless(amount),
            Self::Snow(_) => Self::Snow(amount),
        }
    }

    fn reducible_amount(&mut self) -> Option<&mut GameInt> {
        match self {
            Self::Generic(amount) => Some(amount),
            Self::Colored(_, _) | Self::Hybrid(_, _, _) | Self::Colorless(_) | Self::Snow(_) => {
                None
            }
        }
    }
}
