//! Repeating a process replenishes verified fuel without erasing charged work.

pub(super) fn charged(
    before: u64,
    initial_replenished: u64,
    after: u64,
    replenished: u64,
) -> Option<u64> {
    before
        .checked_add(replenished.checked_sub(initial_replenished)?)?
        .checked_sub(after)
}

pub(super) fn valid(
    evaluation: &crate::state::ProgramEvaluation,
    program: &vizier_rules::Program,
    bound: u64,
) -> bool {
    if evaluation.clash_replenished_work == 0 {
        return true;
    }
    bound != 0
        && evaluation.clash_replenished_work.is_multiple_of(bound)
        && program.operations.iter().any(|operation| {
            let vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::Clash,
                inputs,
                ..
            } = operation
            else {
                return false;
            };
            let [_, repeat, ..] = inputs.as_slice() else {
                return false;
            };
            program.operations.iter().any(|operation| {
                matches!(operation,
                vizier_rules::Operation::ConstBool { out, value: true } if out == repeat)
            })
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::charged;
    pub(crate) fn repetitions_preserve_charges_across_decisions_and_work_slices() {
        // A fresh ten-unit invocation replaces an exhausted previous invocation.
        assert_eq!(charged(2, 0, 12, 10), Some(0));
        assert_eq!(charged(2, 0, 7, 10), Some(5));
        // Later slices use their original allowance and replenishment fence.
        assert_eq!(charged(7, 10, 4, 20), Some(13));
        assert_eq!(charged(10, 0, 4, 20), Some(26));
        assert_eq!(charged(7, 10, 4, 9), None);
        assert_eq!(charged(7, 0, 8, 0), None);
        assert_eq!(charged(u64::MAX, 0, 0, 1), None);
    }
}
