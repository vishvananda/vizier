//! Destruction batches with game-owned prevention and replacement hooks.
//!
//! Every hook reads the same pre-event state. Redirected destruction joins the
//! batch; completed destructions are coalesced even when an original request and
//! a replacement both destroy an object. Applied replacement identities, rather
//! than visited object identities, stop replacement cycles. Planning never commits partial changes.

use std::collections::{BTreeSet, VecDeque};

/// The game's interpretation of one proposed destruction.
pub enum Step<O, M, K> {
    Destroy,
    Prevent,
    Replace {
        key: K,
        mutations: Vec<M>,
        destroy: Option<O>,
    },
}

pub type RuleStep<R> =
    Step<<R as Rules>::Object, <R as Rules>::Mutation, <R as Rules>::Replacement>;

/// Read access and game rules for an immutable destruction proposal.
pub trait Rules {
    type Object: Copy + Ord;
    type Mutation;
    type Replacement: Copy + Ord;
    type Error;

    /// Resolve prevention or replacement without changing authoritative state.
    ///
    /// # Errors
    /// A game may require a choice before it can finish this proposal.
    fn destruction(
        &mut self,
        object: Self::Object,
        applied: &BTreeSet<Self::Replacement>,
        redirected: bool,
    ) -> Result<RuleStep<Self>, Self::Error>;

    /// Reject a hook that tries to apply the same replacement twice.
    fn reapplied_replacement(&self) -> Self::Error;
}

pub struct Plan<O, M> {
    pub destroyed: Vec<O>,
    pub mutations: Vec<M>,
}

/// Plan a simultaneous batch, including replacement-caused destruction.
///
/// # Errors
/// Propagates rule-hook errors; no incomplete plan is returned or installed.
pub fn plan<R: Rules>(
    rules: &mut R,
    objects: impl IntoIterator<Item = R::Object>,
) -> Result<Plan<R::Object, R::Mutation>, R::Error> {
    let mut originals = BTreeSet::new();
    let mut pending = objects
        .into_iter()
        .filter(|object| originals.insert(*object))
        .map(|object| (object, false))
        .collect::<VecDeque<_>>();
    let mut finished = BTreeSet::new();
    let mut applied = BTreeSet::new();
    let mut plan = Plan {
        destroyed: Vec::new(),
        mutations: Vec::new(),
    };
    while let Some((object, redirected)) = pending.pop_front() {
        if finished.contains(&object) {
            continue;
        }
        match rules.destruction(object, &applied, redirected)? {
            Step::Destroy => {
                finished.insert(object);
                plan.destroyed.push(object);
            }
            Step::Prevent => {
                finished.insert(object);
            }
            Step::Replace {
                key,
                mutations,
                destroy,
            } => {
                if !applied.insert(key) {
                    return Err(rules.reapplied_replacement());
                }
                plan.mutations.extend(mutations);
                pending.extend(destroy.map(|object| (object, true)));
            }
        }
    }
    Ok(plan)
}
