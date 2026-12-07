//! Work-slice admission shared by interpreters over game-owned counters.

/// Charge an indivisible operation only when the slice has enough credit.
/// A refused charge leaves the credit unchanged for resumption.
#[must_use]
pub fn spend(available: &mut u64, required: u64) -> bool {
    if let Some(remaining) = available.checked_sub(required) {
        *available = remaining;
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::spend;

    #[test]
    fn refused_work_preserves_credit_and_exact_exhaustion_is_allowed() {
        let mut available = 3;
        assert!(!spend(&mut available, 4));
        assert_eq!(available, 3);
        assert!(spend(&mut available, 2));
        assert_eq!(available, 1);
        assert!(spend(&mut available, 1));
        assert_eq!(available, 0);
        assert!(!spend(&mut available, 1));
        assert!(spend(&mut available, 0));
    }
}
