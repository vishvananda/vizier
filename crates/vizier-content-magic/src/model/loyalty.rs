//! CR 606.4: the signed counter payment of a loyalty ability.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoyaltyCost {
    Fixed(i64),
    RemoveChosenX,
}

impl LoyaltyCost {
    #[must_use]
    pub fn delta(self, chosen_x: Option<i64>) -> Option<i64> {
        match self {
            Self::Fixed(delta) => Some(delta),
            Self::RemoveChosenX => chosen_x.filter(|x| *x >= 0)?.checked_neg(),
        }
    }

    #[must_use]
    pub fn oracle_prefix(self) -> String {
        match self {
            Self::Fixed(delta) if delta > 0 => format!("+{delta}"),
            Self::Fixed(delta) if delta < 0 => format!("−{}", delta.unsigned_abs()),
            Self::Fixed(_) => "0".to_owned(),
            Self::RemoveChosenX => "−X".to_owned(),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::LoyaltyCost;

    pub(crate) fn loyalty_payment_preserves_sign_zero_and_chosen_x() {
        for (cost, delta, prefix) in [
            (LoyaltyCost::Fixed(2), 2, "+2"),
            (LoyaltyCost::Fixed(-2), -2, "−2"),
            (LoyaltyCost::Fixed(0), 0, "0"),
            (LoyaltyCost::RemoveChosenX, -3, "−X"),
        ] {
            assert_eq!(cost.delta(Some(3)), Some(delta));
            assert_eq!(cost.oracle_prefix(), prefix);
        }
        assert_eq!(LoyaltyCost::RemoveChosenX.delta(None), None);
        assert_eq!(LoyaltyCost::RemoveChosenX.delta(Some(-1)), None);
    }
}
