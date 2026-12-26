//! Enumerate the undivided target-group domain; production owns target legality.
use super::decision_indices as indices;
use super::{
    BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES,
    PendingTargetDecision, TargetSelection, VisibleTarget, VisibleTargetDecision,
};
use indices::Shape;
use std::collections::BTreeSet;
use vizier_engine::target_relation::answer_holds;

pub const MAX_ENUMERATED_TARGET_GROUPS: usize = 64;
pub const MAX_ENUMERATED_TARGET_CANDIDATES: usize = 1024;
pub const MAX_ENUMERATED_TARGET_POSITIONS: usize = 64;

/// Recipient-local selected targets. Occurrence is the original view fence,
/// not a portable identity and not a replacement for the native group ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTargetSelection {
    pub group_id: u32,
    pub occurrence_id: u64,
    pub targets: Vec<VisibleTarget>,
    pub divisions: Vec<i64>,
}

impl PendingTargetDecision {
    /// Enumerates selections with empty division vectors. `complete` covers
    /// this undivided request only, not allocation payloads or later requests.
    ///
    /// # Errors
    /// Rejects malformed groups, duplicate candidates/IDs and structural excess.
    pub fn bounded_undivided_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<TargetSelection>>, DecisionEnumerationError> {
        preflight(
            self.groups.len(),
            self.groups.iter().map(|group| group.legal_targets.len()),
            limit,
        )?;
        let shapes = self
            .groups
            .iter()
            .map(|group| {
                let keys = group
                    .legal_targets
                    .iter()
                    .map(|target| match target {
                        super::Target::Player(player) => (0, u64::from(player.0), 0),
                        super::Target::Object(object) => {
                            (1, u64::from(object.slot), object.generation)
                        }
                    })
                    .collect::<BTreeSet<_>>();
                shape(
                    group.id,
                    group.minimum,
                    group.maximum,
                    group.ordered,
                    group.allow_repeated,
                    group.legal_targets.len(),
                    keys.len(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let partitions = self
            .groups
            .iter()
            .map(|group| partition_positions(&group.legal_targets, &group.candidate_partitions))
            .collect::<Result<Vec<_>, _>>()?;
        let domain = selections_in_partitions(&shapes, &partitions, limit)?;
        Ok(BoundedDecisionChoices {
            complete: domain.complete,
            choices: domain
                .choices
                .into_iter()
                .map(|selection| {
                    self.groups
                        .iter()
                        .zip(selection)
                        .map(|(group, selected)| TargetSelection {
                            group_id: group.id,
                            targets: selected
                                .into_iter()
                                .map(|index| group.legal_targets[index])
                                .collect(),
                            divisions: Vec::new(),
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|answer| {
                    let answered = self
                        .groups
                        .iter()
                        .zip(answer)
                        .map(|(group, selected)| {
                            (
                                group.id,
                                group.relations.as_slice(),
                                selected.targets.as_slice(),
                            )
                        })
                        .collect::<Vec<_>>();
                    answer_holds(&answered)
                })
                .collect(),
        })
    }
}

impl VisibleTargetDecision {
    /// Enumerates the recipient-visible undivided domain. Handles and occurrence
    /// fences remain local to this request and must be rebound across worlds.
    ///
    /// # Errors
    /// Rejects malformed groups, duplicate candidates/IDs and structural excess.
    pub fn bounded_undivided_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<VisibleTargetSelection>>, DecisionEnumerationError> {
        preflight(
            self.groups.len(),
            self.groups.iter().map(|group| group.candidates.len()),
            limit,
        )?;
        let shapes = self
            .groups
            .iter()
            .map(|group| {
                let keys = group
                    .candidates
                    .iter()
                    .map(|target| match target {
                        VisibleTarget::Player(player) => (0, u64::from(player.0)),
                        VisibleTarget::Handle(handle) => (1, *handle),
                        VisibleTarget::Team(team) => (2, u64::from(*team)),
                    })
                    .collect::<BTreeSet<_>>();
                shape(
                    group.id,
                    group.minimum,
                    group.maximum,
                    group.ordered,
                    group.allow_repeated,
                    group.candidates.len(),
                    keys.len(),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let partitions = self
            .groups
            .iter()
            .map(|group| partition_positions(&group.candidates, &group.candidate_partitions))
            .collect::<Result<Vec<_>, _>>()?;
        let domain = selections_in_partitions(&shapes, &partitions, limit)?;
        Ok(BoundedDecisionChoices {
            complete: domain.complete,
            choices: domain
                .choices
                .into_iter()
                .map(|selection| {
                    self.groups
                        .iter()
                        .zip(selection)
                        .map(|(group, selected)| VisibleTargetSelection {
                            group_id: group.id,
                            occurrence_id: group.occurrence_id,
                            targets: selected
                                .into_iter()
                                .map(|index| group.candidates[index])
                                .collect(),
                            divisions: Vec::new(),
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|answer| {
                    let answered = self
                        .groups
                        .iter()
                        .zip(answer)
                        .map(|(group, selected)| {
                            (
                                group.id,
                                group.relations.as_slice(),
                                selected.targets.as_slice(),
                            )
                        })
                        .collect::<Vec<_>>();
                    answer_holds(&answered)
                })
                .collect(),
        })
    }

    /// Enumerate complete target answers, including positive shares for a
    /// chosen damage division. `complete` is false if either the selection or
    /// allocation domain exceeds `limit`.
    ///
    /// # Errors
    /// Rejects malformed groups or structural and choice bounds.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<VisibleTargetSelection>>, DecisionEnumerationError> {
        let base = self.bounded_undivided_selections(limit)?;
        let mut choices = Vec::new();
        let mut complete = base.complete;
        for selection in base.choices {
            let mut expanded = vec![Vec::new()];
            for (group, selected) in self.groups.iter().zip(selection) {
                let allocations = match group.division_total {
                    Some(total) => {
                        let count = selected.targets.len();
                        let least = if group.division_at_most {
                            i64::try_from(count).unwrap_or(i64::MAX).min(total)
                        } else {
                            total
                        };
                        (least..=total)
                            .rev()
                            .flat_map(|sum| positive_allocations(sum, count, limit))
                            .take(limit.saturating_add(1))
                            .collect()
                    }
                    None => vec![Vec::new()],
                };
                let mut next = Vec::new();
                for prefix in &expanded {
                    for allocation in &allocations {
                        if next.len() > limit {
                            break;
                        }
                        let mut answer = prefix.clone();
                        let mut selected = selected.clone();
                        selected.divisions.clone_from(allocation);
                        answer.push(selected);
                        next.push(answer);
                    }
                }
                expanded = next;
            }
            for answer in expanded {
                if choices.len() == limit {
                    complete = false;
                    break;
                }
                choices.push(answer);
            }
            if !complete && choices.len() == limit {
                break;
            }
        }
        Ok(BoundedDecisionChoices { choices, complete })
    }
}

fn positive_allocations(total: i64, count: usize, limit: usize) -> Vec<Vec<i64>> {
    fn append(
        remaining: i64,
        count: usize,
        prefix: &mut Vec<i64>,
        out: &mut Vec<Vec<i64>>,
        limit: usize,
    ) {
        if out.len() > limit {
            return;
        }
        if count == 1 {
            prefix.push(remaining);
            out.push(prefix.clone());
            prefix.pop();
            return;
        }
        let maximum = remaining - i64::try_from(count - 1).unwrap_or(i64::MAX);
        for share in 1..=maximum {
            prefix.push(share);
            append(remaining - share, count - 1, prefix, out, limit);
            prefix.pop();
            if out.len() > limit {
                break;
            }
        }
    }
    let mut result = Vec::new();
    if count == 0 || total < i64::try_from(count).unwrap_or(i64::MAX) {
        return result;
    }
    append(total, count, &mut Vec::new(), &mut result, limit);
    result
}

fn preflight(
    groups: usize,
    counts: impl Iterator<Item = usize>,
    limit: usize,
) -> Result<(), DecisionEnumerationError> {
    if groups > MAX_ENUMERATED_TARGET_GROUPS
        || limit > MAX_ENUMERATED_DECISION_CHOICES
        || counts.fold(0usize, usize::saturating_add) > MAX_ENUMERATED_TARGET_CANDIDATES
    {
        return Err(DecisionEnumerationError::Limit);
    }
    Ok(())
}

fn shape(
    id: u32,
    minimum: u32,
    maximum: u32,
    ordered: bool,
    repeated: bool,
    count: usize,
    unique: usize,
) -> Result<(u32, Shape), DecisionEnumerationError> {
    if minimum > maximum || count != unique {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let maximum = if count == 0 {
        0
    } else if repeated {
        maximum as usize
    } else {
        (maximum as usize).min(count)
    };
    Ok((
        id,
        Shape {
            count,
            minimum: minimum as usize,
            maximum,
            ordered,
            repeated,
        },
    ))
}

#[cfg(test)]
fn selections(
    shapes: &[(u32, Shape)],
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<Vec<usize>>>, DecisionEnumerationError> {
    selections_in_partitions(shapes, &vec![Vec::new(); shapes.len()], limit)
}

fn selections_in_partitions(
    shapes: &[(u32, Shape)],
    partitions: &[Vec<Vec<usize>>],
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<Vec<usize>>>, DecisionEnumerationError> {
    if limit > MAX_ENUMERATED_DECISION_CHOICES
        || shapes.len() > MAX_ENUMERATED_TARGET_GROUPS
        || shapes
            .iter()
            .map(|(_, s)| s.count)
            .fold(0usize, usize::saturating_add)
            > MAX_ENUMERATED_TARGET_CANDIDATES
        || shapes
            .iter()
            .map(|(_, s)| s.maximum)
            .fold(0usize, usize::saturating_add)
            > MAX_ENUMERATED_TARGET_POSITIONS
    {
        return Err(DecisionEnumerationError::Limit);
    }
    if shapes.is_empty()
        || shapes
            .iter()
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>()
            .len()
            != shapes.len()
    {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    // One extra selection witnesses truncation without multiplying cardinalities.
    // Sum of per-group maximum sizes bounds retained target slots and output.
    let domains: Vec<_> = shapes
        .iter()
        .zip(partitions)
        .map(|((_, shape), partitions)| partition_prefix(*shape, partitions, limit + 1))
        .collect();
    let mut choices = Vec::new();
    if domains.iter().any(Vec::is_empty) {
        return Ok(BoundedDecisionChoices {
            choices,
            complete: true,
        });
    }
    let mut cursor = vec![0; domains.len()];
    loop {
        if choices.len() == limit {
            return Ok(BoundedDecisionChoices {
                choices,
                complete: false,
            });
        }
        choices.push(
            domains
                .iter()
                .zip(&cursor)
                .map(|(domain, index)| domain[*index].clone())
                .collect(),
        );
        let mut advanced = false;
        for index in (0..cursor.len()).rev() {
            if cursor[index] + 1 < domains[index].len() {
                cursor[index] += 1;
                advanced = true;
                break;
            }
            cursor[index] = 0;
        }
        if !advanced {
            return Ok(BoundedDecisionChoices {
                choices,
                complete: true,
            });
        }
    }
}

fn partition_positions<T: PartialEq>(
    candidates: &[T],
    partitions: &[Vec<T>],
) -> Result<Vec<Vec<usize>>, DecisionEnumerationError> {
    let mut positions = BTreeSet::new();
    let invalid = DecisionEnumerationError::InvalidRequest;
    let groups = partitions
        .iter()
        .map(|partition| {
            if partition.is_empty() {
                return Err(invalid);
            }
            partition
                .iter()
                .map(|member| {
                    let position = candidates
                        .iter()
                        .position(|candidate| candidate == member)
                        .ok_or(invalid)?;
                    positions
                        .insert(position)
                        .then_some(position)
                        .ok_or(invalid)
                })
                .collect()
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !partitions.is_empty() && positions.len() != candidates.len() {
        return Err(invalid);
    }
    Ok(groups)
}

fn partition_prefix(shape: Shape, partitions: &[Vec<usize>], limit: usize) -> Vec<Vec<usize>> {
    if partitions.is_empty() {
        return indices::prefix(shape, limit);
    }
    let mut choices = Vec::new();
    let mut included_empty = false;
    for partition in partitions {
        let mut local = Shape {
            count: partition.len(),
            ..shape
        };
        if !local.repeated {
            local.maximum = local.maximum.min(local.count);
        }
        for selection in indices::prefix(local, limit) {
            if selection.is_empty() {
                if included_empty {
                    continue;
                }
                included_empty = true;
            }
            choices.push(
                selection
                    .into_iter()
                    .map(|index| partition[index])
                    .collect(),
            );
            if choices.len() == limit {
                return choices;
            }
        }
    }
    choices
}

#[cfg(test)]
#[path = "decision_targets_tests.rs"]
mod tests;
