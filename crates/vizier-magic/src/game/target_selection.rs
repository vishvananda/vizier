use super::{PendingTargetGroup, TargetSelection};
use crate::state::{
    DivisionAssignment, StackChoices, TargetGroup, TargetOccurrenceId, TargetSpecId,
};
use vizier_engine::target_relation::answer_holds;

pub(super) fn validate(
    expected: &[PendingTargetGroup],
    actual: &[TargetSelection],
) -> Option<StackChoices> {
    if expected.len() != actual.len() {
        return None;
    }
    let mut target_groups = Vec::with_capacity(expected.len());
    let mut divisions = Vec::new();
    for group in expected {
        let selection = actual
            .iter()
            .find(|selection| selection.group_id == group.id)?;
        if (!selection.divisions.is_empty() && selection.divisions.len() != selection.targets.len())
            || selection.divisions.iter().any(|amount| *amount < 0)
            || !vizier_engine::target::in_single_partition(
                &group.candidate_partitions,
                &selection.targets,
            )
            || !vizier_engine::target::validate_selection(
                &selection.targets,
                vizier_engine::target::SelectionLimits {
                    minimum: group.minimum,
                    maximum: group.maximum,
                    allow_repeated: group.allow_repeated,
                },
                |target| Ok::<_, std::convert::Infallible>(group.legal_targets.contains(target)),
            )
            .ok()?
        {
            return None;
        }
        append(selection, &mut target_groups, &mut divisions)?;
    }
    let answered = expected
        .iter()
        .filter_map(|group| {
            actual
                .iter()
                .find(|selection| selection.group_id == group.id)
                .map(|selection| {
                    (
                        group.id,
                        group.relations.as_slice(),
                        selection.targets.as_slice(),
                    )
                })
        })
        .collect::<Vec<_>>();
    if !answer_holds(&answered) {
        return None;
    }
    Some(StackChoices {
        target_groups,
        divisions,
        ..StackChoices::default()
    })
}

/// Keep only candidate sets that can satisfy the announced count after filtering.
pub(super) fn restrict_offer_to_partitions(group: &mut PendingTargetGroup) {
    if group.candidate_partitions.is_empty() {
        return;
    }
    for partition in &mut group.candidate_partitions {
        partition.retain(|target| group.legal_targets.contains(target));
    }
    group.candidate_partitions.retain(|partition| {
        !partition.is_empty() && (group.allow_repeated || partition.len() >= group.minimum as usize)
    });
    group.legal_targets.retain(|target| {
        group
            .candidate_partitions
            .iter()
            .any(|partition| partition.contains(target))
    });
    if !group.allow_repeated {
        let largest = group
            .candidate_partitions
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        group.maximum = group
            .maximum
            .min(u32::try_from(largest).unwrap_or(u32::MAX));
    }
}

/// Temporary declaration used for dependent target discovery. This establishes
/// structure only; callers must validate against production target offers.
pub(super) fn declare(actual: &[TargetSelection]) -> Option<StackChoices> {
    let mut choices = StackChoices::default();
    let mut groups = std::collections::BTreeSet::new();
    for selection in actual {
        if selection.group_id == 0 || !groups.insert(selection.group_id) {
            return None;
        }
        append(
            selection,
            &mut choices.target_groups,
            &mut choices.divisions,
        )?;
    }
    Some(choices)
}

fn append(
    selection: &TargetSelection,
    target_groups: &mut Vec<TargetGroup>,
    divisions: &mut Vec<DivisionAssignment>,
) -> Option<()> {
    if (!selection.divisions.is_empty() && selection.divisions.len() != selection.targets.len())
        || selection.divisions.iter().any(|amount| *amount < 0)
    {
        return None;
    }
    let occurrence = TargetOccurrenceId(u64::from(selection.group_id));
    for (target_index, amount) in selection.divisions.iter().copied().enumerate() {
        divisions.push(DivisionAssignment {
            occurrence,
            target_index: u16::try_from(target_index).ok()?,
            amount: amount.into(),
        });
    }
    target_groups.push(TargetGroup {
        occurrence,
        restriction: TargetSpecId(selection.group_id),
        targets: selection
            .targets
            .iter()
            .copied()
            .map(super::resolve_targets::target_ref)
            .collect(),
    });
    Some(())
}
