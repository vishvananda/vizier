//! Shared combat declaration and damage-assignment procedures.
//! Games supply eligibility, committed power, lethal thresholds and spill rules.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignmentError {
    Duplicate,
    Illegal,
    Negative,
    Total,
    Overflow,
}

/// Validate a simultaneous declaration before committing any expenditure.
///
/// # Errors
/// Rejects repeated actors and declarations refused by the game's rule hook.
pub fn validate_declarations<A: Copy + Ord, T>(
    declarations: &[(A, T)],
    mut legal: impl FnMut(A, &T) -> bool,
) -> Result<(), AssignmentError> {
    let mut seen = BTreeSet::new();
    for (actor, target) in declarations {
        if !seen.insert(*actor) {
            return Err(AssignmentError::Duplicate);
        }
        if !legal(*actor, target) {
            return Err(AssignmentError::Illegal);
        }
    }
    Ok(())
}

/// Validate an exact division without imposing an ordering on its recipients.
///
/// # Errors
/// Rejects negative, duplicate, illegal or incorrectly totalled assignments.
pub fn validate_division<T: Copy + Ord>(
    total: i64,
    assignments: &[(T, i64)],
    mut legal: impl FnMut(T) -> bool,
) -> Result<(), AssignmentError> {
    let mut seen = BTreeSet::new();
    let mut sum = 0_i64;
    for &(target, amount) in assignments {
        if amount < 0 {
            return Err(AssignmentError::Negative);
        }
        if !seen.insert(target) {
            return Err(AssignmentError::Duplicate);
        }
        if !legal(target) {
            return Err(AssignmentError::Illegal);
        }
        sum = sum.checked_add(amount).ok_or(AssignmentError::Overflow)?;
    }
    if sum != total {
        return Err(AssignmentError::Total);
    }
    Ok(())
}

/// Magic's automatic front-to-back assignment, with an explicit final overflow rule.
/// Returns assignments and unassigned excess. Threshold evaluation is lazy, as in
/// Magic: the last recipient's threshold is not queried when it absorbs excess.
///
/// # Errors
/// Propagates a game-owned threshold error.
pub fn ordered_damage<T: Copy, E>(
    targets: &[T],
    amount: i64,
    last_absorbs_excess: bool,
    mut lethal: impl FnMut(T) -> Result<i64, E>,
) -> Result<(Vec<(T, i64)>, i64), E> {
    let mut remaining = amount.max(0);
    let mut assignments = Vec::with_capacity(targets.len());
    for (index, &target) in targets.iter().enumerate() {
        let assigned = if last_absorbs_excess && index + 1 == targets.len() {
            remaining
        } else {
            remaining.min(lethal(target)?.max(0))
        };
        remaining -= assigned;
        assignments.push((target, assigned));
    }
    Ok((assignments, remaining))
}
