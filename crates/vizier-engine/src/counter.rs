//! Canonical positive counter quantities. Each game declares its own limit.

use crate::ids::CounterKindId;
use std::collections::BTreeMap;
use vizier_core::{CheckedI64, NumericOverflow};

pub type CounterBag = BTreeMap<CounterKindId, CheckedI64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterBagError {
    TooManyKinds,
    NonpositiveQuantity,
}

/// Validate bounds and canonical quantities. Zero is represented by absence.
///
/// # Errors
/// Rejects oversized bags and zero/negative entries without normalizing them.
pub fn validate_counter_bag(bag: &CounterBag, maximum_kinds: usize) -> Result<(), CounterBagError> {
    if bag.len() > maximum_kinds {
        return Err(CounterBagError::TooManyKinds);
    }
    if bag.values().any(|amount| amount.get() <= 0) {
        return Err(CounterBagError::NonpositiveQuantity);
    }
    Ok(())
}

/// Plan one counter instruction after earlier changes to the same recipient and kind.
/// The game adapter supplies the current quantity and filters pending events to
/// their resulting quantities. Each instruction retains its own before/after
/// pair; removals saturate at zero and zero changes emit no event.
///
/// # Errors
/// Returns an overflow if the resulting quantity cannot be represented.
pub fn plan_change_after(
    current: CheckedI64,
    amount: CheckedI64,
    mut prior: impl DoubleEndedIterator<Item = CheckedI64>,
) -> Result<Option<(CheckedI64, CheckedI64)>, NumericOverflow> {
    let before = prior.next_back().unwrap_or(current);
    let delta = if amount.get() < 0 {
        CheckedI64::new(amount.get().max(-before.get()))
    } else {
        amount
    };
    let after = before.checked_add(delta)?;
    Ok((after != before).then_some((before, after)))
}

/// Apply registered characteristic deltas in canonical counter-kind order.
/// Games own registrations, characteristic slots and absent-value semantics.
/// An unregistered kind contributes nothing. On overflow, earlier changes
/// remain in the caller's disposable characteristic calculation.
pub fn apply_registered_deltas<const N: usize>(
    bag: &CounterBag,
    current: &mut [Option<CheckedI64>; N],
    mut registered: impl FnMut(CounterKindId) -> Option<[CheckedI64; N]>,
) -> Option<()> {
    for (&kind, &amount) in bag {
        if let Some(delta) = registered(kind) {
            apply_scaled_delta(current, delta, amount)?;
        }
    }
    Some(())
}

/// Scale every component before applying any, including absent characteristics.
/// Preserve absent characteristics and the original component-by-component
/// overflow order. The caller owns rollback if a later addition fails.
pub fn apply_scaled_delta<const N: usize>(
    current: &mut [Option<CheckedI64>; N],
    delta: [CheckedI64; N],
    amount: CheckedI64,
) -> Option<()> {
    let mut scaled = [CheckedI64::ZERO; N];
    for (output, value) in scaled.iter_mut().zip(delta) {
        *output = CheckedI64::new(value.get().checked_mul(amount.get())?);
    }
    for (value, delta) in current.iter_mut().zip(scaled) {
        if let Some(quantity) = value {
            *quantity = quantity.checked_add(delta).ok()?;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_keeps_absence_distinct_from_zero_and_preserves_quantities() {
        assert_eq!(validate_counter_bag(&CounterBag::new(), 0), Ok(()));
        let mut bag = CounterBag::from([(CounterKindId(7), CheckedI64::new(2))]);
        assert_eq!(validate_counter_bag(&bag, 1), Ok(()));
        assert_eq!(bag[&CounterKindId(7)].get(), 2);
        assert_eq!(
            validate_counter_bag(&bag, 0),
            Err(CounterBagError::TooManyKinds)
        );
        for amount in [0, -1] {
            bag.insert(CounterKindId(7), CheckedI64::new(amount));
            assert_eq!(
                validate_counter_bag(&bag, 1),
                Err(CounterBagError::NonpositiveQuantity)
            );
            assert_eq!(bag[&CounterKindId(7)].get(), amount);
        }
    }
}
