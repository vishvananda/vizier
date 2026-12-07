//! Resolution-time filtering of game-owned target selections.
use crate::ids::{TargetOccurrenceId, TargetSpecId};
use crate::target::TargetGroup;

/// Borrow a selected occurrence without changing its game-owned storage.
pub struct GroupRef<'a, T> {
    pub occurrence: TargetOccurrenceId,
    pub restriction: TargetSpecId,
    pub targets: &'a [T],
}
impl<'a, T> From<&'a TargetGroup<T>> for GroupRef<'a, T> {
    fn from(group: &'a TargetGroup<T>) -> Self {
        Self {
            occurrence: group.occurrence,
            restriction: group.restriction,
            targets: &group.targets,
        }
    }
}

pub trait Rules<T> {
    type Context;
    type Error;
    /// Bind the declared restriction, even when the selected group is empty.
    /// # Errors
    /// Refuses a missing or invalid declaration rather than treating it as an
    /// empty set of legal targets.
    fn bind(&self, group: &GroupRef<'_, T>) -> Result<Self::Context, Self::Error>;
    /// # Errors
    /// Distinguishes a failed game query from an illegal target.
    fn legal(&self, context: &Self::Context, target: &T) -> Result<bool, Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilteredGroup<T> {
    pub occurrence: TargetOccurrenceId,
    pub restriction: TargetSpecId,
    pub selected_count: usize,
    /// Original selected indices and legal targets, without renumbering.
    pub targets: Vec<(usize, T)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilteredTargets<T> {
    pub groups: Vec<FilteredGroup<T>>,
}
impl<T> FilteredTargets<T> {
    /// An untargeted action or an optional empty selection still resolves.
    #[must_use]
    pub fn all_illegal(&self) -> bool {
        self.groups.iter().any(|group| group.selected_count != 0)
            && self.groups.iter().all(|group| group.targets.is_empty())
    }

    /// Flatten legal targets in occurrence and selection order. Callers needing
    /// division positions must instead retain each group's original indices.
    pub fn into_targets(self) -> impl Iterator<Item = T> {
        self.groups
            .into_iter()
            .flat_map(|group| group.targets.into_iter().map(|(_, target)| target))
    }
}

/// Bind each group once and check every selected target in its original order.
/// Preserve empty groups, repeated selections and original division positions.
/// The inputs remain unchanged; no payment, selection or state mutation occurs.
/// # Errors
/// Stops at the first binding/query error without returning a partial result.
pub fn filter<'a, T: Clone + 'a, R: Rules<T>>(
    rules: &R,
    selected: impl IntoIterator<Item = GroupRef<'a, T>>,
) -> Result<FilteredTargets<T>, R::Error> {
    let mut groups = Vec::new();
    for group in selected {
        let context = rules.bind(&group)?;
        let mut targets = Vec::new();
        for (index, target) in group.targets.iter().enumerate() {
            if rules.legal(&context, target)? {
                targets.push((index, target.clone()));
            }
        }
        groups.push(FilteredGroup {
            occurrence: group.occurrence,
            restriction: group.restriction,
            selected_count: group.targets.len(),
            targets,
        });
    }
    Ok(FilteredTargets { groups })
}

#[cfg(test)]
#[path = "target_filter_tests.rs"]
mod tests;

/// Filter a candidate set by a different current controller, including teammates.
/// # Errors
/// Propagates a controller query failure without returning a partial selection.
pub fn controlled_by_other<T, P: Eq, E>(
    candidates: impl IntoIterator<Item = T>,
    player: &P,
    mut controller: impl FnMut(&T) -> Result<Option<P>, E>,
) -> Result<Vec<T>, E> {
    let mut selected = Vec::new();
    for candidate in candidates {
        if controller(&candidate)?.is_some_and(|actual| actual != *player) {
            selected.push(candidate);
        }
    }
    Ok(selected)
}
