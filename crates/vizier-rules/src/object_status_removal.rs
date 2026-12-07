//! Typed public object statuses removable by one effect action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectStatusRemoval {
    Prepared,
    Suspected,
}
impl ObjectStatusRemoval {
    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Prepared),
            2 => Some(Self::Suspected),
            _ => None,
        }
    }
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Prepared => 1,
            Self::Suspected => 2,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::ObjectStatusRemoval;
    #[test]
    fn rejects_unrecognized_object_status() {
        for value in [i64::MIN, -1, 0, 3, i64::MAX] {
            assert_eq!(ObjectStatusRemoval::from_operand(value), None);
        }
        for value in [
            ObjectStatusRemoval::Prepared,
            ObjectStatusRemoval::Suspected,
        ] {
            assert_eq!(
                ObjectStatusRemoval::from_operand(value.operand()),
                Some(value)
            );
        }
    }
}
