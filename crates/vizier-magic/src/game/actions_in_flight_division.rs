use super::DIVIDED_TARGET_GROUP;
use crate::game::EngineFault;
use crate::state::StackChoices;

/// CR 601.2d requires one positive share per target and the announced total.
/// A damage spell choosing no targets does not divide its damage at all.
pub(super) fn validate_target_division(
    choices: &StackChoices,
    total: i64,
    allow_empty: bool,
    at_most: bool,
) -> Result<(), EngineFault> {
    let divided = crate::state::TargetOccurrenceId(DIVIDED_TARGET_GROUP);
    let group = choices
        .target_groups
        .iter()
        .find(|group| group.occurrence == divided)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if u64::from(group.restriction.0) != divided.0 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut shares = vec![None; group.targets.len()];
    for division in &choices.divisions {
        let index = usize::from(division.target_index);
        if division.occurrence != divided
            || division.amount <= vizier_core::CheckedI64::ZERO
            || index >= shares.len()
            || shares[index].replace(division.amount).is_some()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    let allocated = shares
        .into_iter()
        .try_fold(vizier_core::CheckedI64::ZERO, |sum, share| {
            sum.checked_add(share.ok_or(EngineFault::InvalidInFlightChoices)?)
                .map_err(|_| EngineFault::InvalidInFlightChoices)
        })?;
    let short = at_most && allocated.get() < total;
    if allocated.get() != total && !short && !(allow_empty && group.targets.is_empty()) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

#[cfg(test)]
pub(in crate::game) fn assert_division_regressions() {
    division_tests::divisions_reject_duplicate_indices_wrong_groups_and_overflow();
    division_tests::empty_damage_targets_do_not_relax_counter_division_totals();
}

#[cfg(test)]
mod division_tests {
    use super::validate_target_division;
    use crate::state::TargetSpecId;
    use crate::state::{
        DivisionAssignment, StackChoices, TargetGroup, TargetOccurrenceId, TargetRef,
    };
    use vizier_core::{CheckedI64, PlayerId};

    pub(super) fn divisions_reject_duplicate_indices_wrong_groups_and_overflow() {
        let group = TargetOccurrenceId(1);
        let choices = StackChoices {
            target_groups: vec![TargetGroup {
                occurrence: group,
                restriction: TargetSpecId(1),
                targets: vec![
                    TargetRef::Player(PlayerId(1)),
                    TargetRef::Player(PlayerId(2)),
                ],
            }],
            divisions: vec![
                DivisionAssignment {
                    occurrence: group,
                    target_index: 0,
                    amount: CheckedI64::new(4),
                },
                DivisionAssignment {
                    occurrence: group,
                    target_index: 1,
                    amount: CheckedI64::new(2),
                },
            ],
            ..StackChoices::default()
        };
        assert!(validate_target_division(&choices, 6, true, false).is_ok());
        let mut duplicate = choices.clone();
        duplicate.divisions[1].target_index = 0;
        assert!(validate_target_division(&duplicate, 6, true, false).is_err());
        let mut wrong_group = choices.clone();
        wrong_group.divisions[1].occurrence = TargetOccurrenceId(2);
        assert!(validate_target_division(&wrong_group, 6, true, false).is_err());
        let mut overflow = choices;
        overflow.divisions[0].amount = CheckedI64::new(i64::MAX);
        assert!(validate_target_division(&overflow, i64::MAX, true, false).is_err());
    }

    pub(super) fn empty_damage_targets_do_not_relax_counter_division_totals() {
        let choices = StackChoices {
            target_groups: vec![TargetGroup {
                occurrence: TargetOccurrenceId(1),
                restriction: TargetSpecId(1),
                targets: vec![],
            }],
            ..StackChoices::default()
        };
        assert!(validate_target_division(&choices, 6, true, false).is_ok());
        assert!(validate_target_division(&choices, 6, false, false).is_err());
        assert!(validate_target_division(&choices, 0, false, false).is_ok());
    }
}

#[cfg(test)]
mod division_validation_tests {
    use super::validate_target_division;
    use crate::state::{
        DivisionAssignment, StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId,
    };
    use vizier_core::{CheckedI64, PlayerId};

    #[test]
    fn restored_shares_cover_the_announced_group_and_total() {
        let group = TargetOccurrenceId(1);
        let mut choices = StackChoices {
            target_groups: vec![TargetGroup {
                occurrence: group,
                restriction: TargetSpecId(1),
                targets: vec![
                    TargetRef::Player(PlayerId(1)),
                    TargetRef::Player(PlayerId(2)),
                ],
            }],
            divisions: vec![
                DivisionAssignment {
                    occurrence: group,
                    target_index: 0,
                    amount: CheckedI64::new(2),
                },
                DivisionAssignment {
                    occurrence: group,
                    target_index: 1,
                    amount: CheckedI64::new(1),
                },
            ],
            ..StackChoices::default()
        };
        assert!(validate_target_division(&choices, 3, false, false).is_ok());
        choices.divisions[0].amount = CheckedI64::ZERO;
        assert!(validate_target_division(&choices, 3, false, false).is_err());
        choices.divisions[0].amount = CheckedI64::new(4);
        assert!(validate_target_division(&choices, 3, false, false).is_err());
        choices.divisions[0].amount = CheckedI64::new(2);
        choices.divisions[1].target_index = 0;
        assert!(validate_target_division(&choices, 3, false, false).is_err());
        choices.divisions[1].target_index = 1;
        choices.divisions[1].occurrence = TargetOccurrenceId(2);
        assert!(validate_target_division(&choices, 3, false, false).is_err());
        choices.divisions[1].occurrence = group;
        choices.divisions.pop();
        assert!(validate_target_division(&choices, 3, false, false).is_err());
        choices.divisions.push(DivisionAssignment {
            occurrence: group,
            target_index: 1,
            amount: CheckedI64::new(1),
        });
        choices.target_groups[0].restriction = TargetSpecId(2);
        assert!(validate_target_division(&choices, 3, false, false).is_err());
    }
}
