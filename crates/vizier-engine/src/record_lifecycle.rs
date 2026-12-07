//! Record changes accompanying a simultaneous zone-change batch.
//! The planner reads original ownership, migrates all stored references in
//! departure order, and returns only changed records. It never installs them.
use crate::{
    ids::GameInstanceId,
    transition::{ZoneSuccessor, ZoneTransition},
};
use vizier_core::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub object: Option<ObjectId>,
    pub game: GameInstanceId,
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordChange<I, R> {
    pub record: I,
    pub before: R,
    pub after: R,
}

/// Hooks read the same original state and mutate only the planner's record
/// copy. Schema lookup and field vocabulary stay with the owning game.
pub trait ZoneRecordRules {
    type Record: Clone + PartialEq;
    type Transition: ZoneTransition;
    type Error;

    fn origin(&self, record: &Self::Record) -> Origin;
    /// Migrate references even in records whose owner does not depart, including
    /// tombstones. Games retain their scalar/list/nested-field vocabulary.
    fn rebind_values(&self, record: &mut Self::Record, transition: &Self::Transition);
    /// # Errors
    /// Propagates unknown schemas or other game-specific retention refusals.
    fn follows(&self, record: &Self::Record) -> Result<bool, Self::Error>;
    /// A successor is supplied only when exactly one remains in the original
    /// game's scope and the schema follows it. Otherwise retire at the departure.
    fn migrate_owner(
        &self,
        record: &mut Self::Record,
        successor: Option<ObjectId>,
        transition: &Self::Transition,
    );
}

/// Plan against one original record state, without chaining successor ownership
/// through other departures in the same simultaneous batch. Output order is
/// record order; reference migration order is departure order.
/// # Errors
/// Propagates a retention lookup failure without returning partial changes or
/// mutating any input record. A proposal still requires reducer admission.
pub fn plan<'a, I, R: ZoneRecordRules>(
    rules: &R,
    records: impl IntoIterator<Item = (I, &'a R::Record)>,
    transitions: &[R::Transition],
) -> Result<Vec<RecordChange<I, R::Record>>, R::Error>
where
    R::Record: 'a,
{
    let mut changes = Vec::new();
    for (record, before) in records {
        let origin = rules.origin(before);
        let mut after = before.clone();
        for transition in transitions {
            rules.rebind_values(&mut after, transition);
            if origin.live && origin.object == Some(transition.source().object) {
                let follows = rules.follows(before)?;
                let successor = match transition.successors() {
                    [successor] if successor.destination().game == origin.game => {
                        Some(successor.destination().object)
                    }
                    [] | [_, _, ..] | [_] => None,
                };
                rules.migrate_owner(&mut after, successor.filter(|_| follows), transition);
            }
        }
        if after != *before {
            changes.push(RecordChange {
                record,
                before: before.clone(),
                after,
            });
        }
    }
    Ok(changes)
}

#[cfg(test)]
#[path = "record_lifecycle_tests.rs"]
mod tests;
