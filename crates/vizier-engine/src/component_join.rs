//! Admission of a physical component union, independent of a game's layout.
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinError {
    Empty,
    DuplicateComponent,
    DifferentOwner,
}

/// Preserve the ordered physical inventory of a join. Every component must
/// occur once and belong to the receiving owner; callers decide which printed
/// definitions may join and commit the transfer in their event transaction.
///
/// # Errors
/// Returns an error for an empty union, repeated component or different owner.
pub fn owned_union<C: Copy + Ord, O: PartialEq>(
    owner: &O,
    parts: impl IntoIterator<Item = (C, O)>,
) -> Result<Vec<C>, JoinError> {
    let mut seen = BTreeSet::new();
    let mut components = Vec::new();
    for (component, actual_owner) in parts {
        if &actual_owner != owner {
            return Err(JoinError::DifferentOwner);
        }
        if !seen.insert(component) {
            return Err(JoinError::DuplicateComponent);
        }
        components.push(component);
    }
    if components.is_empty() {
        return Err(JoinError::Empty);
    }
    Ok(components)
}
