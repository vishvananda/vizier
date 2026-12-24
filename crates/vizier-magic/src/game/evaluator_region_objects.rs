//! Query-local partial collections. Unobserved cards have no native identity or
//! definition. These values never enter interpreter registers or checkpoints.
use std::collections::{BTreeMap, BTreeSet};

use crate::state::ObjectReference;

/// Region facts for production rule queries, not a state import or disclosure
/// format. Bound references name only currently observed members; a remembered
/// definition or quantity is not enough to bind a live object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionObjectKnowledge(Contents);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Contents {
    /// Native region order, with its top at the end.
    Complete(Vec<ObjectReference>),
    Partial {
        count: u32,
        members: BTreeSet<ObjectReference>,
        /// Permitted positions count from the top, independently of membership.
        positions: BTreeMap<u32, ObjectReference>,
    },
}

impl RegionObjectKnowledge {
    #[must_use]
    pub const fn complete(objects: Vec<ObjectReference>) -> Self {
        Self(Contents::Complete(objects))
    }

    /// Known members are distinct live identities, not remembered quantities or
    /// sampled copies. Every positioned member must also be known as a member.
    #[must_use]
    pub fn partial(
        count: u32,
        members: Vec<ObjectReference>,
        positions: BTreeMap<u32, ObjectReference>,
    ) -> Option<Self> {
        let supplied = members.len();
        let unique = members.into_iter().collect::<BTreeSet<_>>();
        if unique.len() != supplied
            || u32::try_from(unique.len()).ok()? > count
            || unique
                .iter()
                .any(|object| !matches!(object, ObjectReference::Live(_)))
            || positions
                .iter()
                .any(|(depth, object)| *depth >= count || !unique.contains(object))
            || positions.values().collect::<BTreeSet<_>>().len() != positions.len()
        {
            return None;
        }
        Some(Self(Contents::Partial {
            count,
            members: unique,
            positions,
        }))
    }

    #[must_use]
    pub fn count(&self) -> Option<u32> {
        match &self.0 {
            Contents::Complete(objects) => u32::try_from(objects.len()).ok(),
            Contents::Partial { count, .. } => Some(*count),
        }
    }

    pub(in crate::game) fn observed_members(&self) -> Vec<ObjectReference> {
        match &self.0 {
            Contents::Complete(objects) => objects.clone(),
            Contents::Partial { members, .. } => members.iter().cloned().collect(),
        }
    }

    pub(in crate::game) fn positions(&self) -> BTreeMap<u32, ObjectReference> {
        match &self.0 {
            Contents::Complete(_) => BTreeMap::new(),
            Contents::Partial { positions, .. } => positions.clone(),
        }
    }

    #[must_use]
    pub fn contains(&self, object: &ObjectReference) -> Option<bool> {
        match &self.0 {
            Contents::Complete(objects) => Some(objects.contains(object)),
            Contents::Partial { count, members, .. } => {
                if members.contains(object) {
                    Some(true)
                } else if usize::try_from(*count).ok()? == members.len() {
                    Some(false)
                } else {
                    None
                }
            }
        }
    }

    /// Preserve region iteration order. Complete unordered membership is not
    /// enough: a rule may emit sequential effects from the resulting set.
    #[must_use]
    pub fn into_members(self) -> Option<Vec<ObjectReference>> {
        match self.0 {
            Contents::Complete(objects) => Some(objects),
            Contents::Partial {
                count, positions, ..
            } => {
                if usize::try_from(count).ok()? != positions.len() {
                    return None;
                }
                (0..count)
                    .rev()
                    .map(|depth| positions.get(&depth).cloned())
                    .collect()
            }
        }
    }

    /// The members nearest the bottom, from the bottom (rule 401.1).
    #[must_use]
    pub fn bottom(self, requested: usize) -> Option<Vec<ObjectReference>> {
        match self.0 {
            Contents::Complete(objects) => Some(objects.into_iter().take(requested).collect()),
            Contents::Partial {
                count, positions, ..
            } => {
                let requested = requested.min(usize::try_from(count).ok()?);
                let size = usize::try_from(count).ok()?;
                (0..requested)
                    .map(|height| {
                        let depth = u32::try_from(size - 1 - height).ok()?;
                        positions.get(&depth).cloned()
                    })
                    .collect()
            }
        }
    }

    #[must_use]
    pub fn top(self, requested: usize) -> Option<Vec<ObjectReference>> {
        match self.0 {
            Contents::Complete(objects) => {
                Some(objects.into_iter().rev().take(requested).collect())
            }
            Contents::Partial {
                count, positions, ..
            } => {
                let requested = requested.min(usize::try_from(count).ok()?);
                (0..requested)
                    .map(|depth| positions.get(&u32::try_from(depth).ok()?).cloned())
                    .collect()
            }
        }
    }
}
