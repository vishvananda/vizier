//! Combat facts whose references already have permitted graph bindings.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Closure, PaymentEvents, SemanticObjectReference};
use crate::state::{
    BandId, CombatId, CombatMapError, CombatMapper, CombatState, LastKnownId, ObjectReference,
    ObjectRole, Timestamp,
};
use crate::{AnalysisHandle, SemanticEvent, SimulationError};
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::{EventSeq, ObjectId, PlayerId};

/// Local to the selected graph's current combat, not a private transaction ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticCombatHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticBandHandle(pub u64);

pub type SemanticCombatState = CombatState<
    SemanticCombatHandle,
    AnalysisHandle,
    SemanticObjectReference,
    SemanticEvent,
    SemanticBandHandle,
>;

pub(super) fn export(
    closure: &mut Closure<'_>,
    events: &mut PaymentEvents,
) -> Result<Option<SemanticCombatState>, SimulationError> {
    let Some(combat) = closure.engine.active_flow().combat.as_ref() else {
        return Ok(None);
    };
    let bound = crate::MAX_ENUMERATED_OBJECT_CANDIDATES;
    let permanent_bound = crate::MAX_COMBAT_ANALYSIS_PERMANENTS;
    if combat.attackers.len() > permanent_bound || combat.blockers.len() > permanent_bound {
        return Err(SimulationError::WorkBudget);
    }
    let mut edges = combat
        .attackers
        .iter()
        .fold(0usize, |n, row| n.saturating_add(row.blockers_seen.len()));
    edges = combat
        .blockers
        .iter()
        .fold(edges, |n, row| n.saturating_add(row.attackers.len()));
    if let Some(damage) = &combat.damage_step {
        if damage.assignments.len() > permanent_bound
            || damage.first_step_non_strikers.len() > permanent_bound
        {
            return Err(SimulationError::WorkBudget);
        }
        edges = damage
            .assignments
            .iter()
            .fold(edges, |n, row| n.saturating_add(row.recipients.len()));
    }
    if edges > bound {
        return Err(SimulationError::WorkBudget);
    }
    bind_departed(closure, combat)?;
    let mut mapper = Mapper {
        closure,
        events,
        bands: BTreeMap::new(),
    };
    combat
        .try_map_references(&mut mapper)
        .map(Some)
        .map_err(|error| unmapped(&error))
}

fn unmapped(error: &CombatMapError<SimulationError>) -> SimulationError {
    match error {
        CombatMapError::Binding(error) => *error,
        CombatMapError::CollapsedBlockerHistory => SimulationError::InvalidObservation,
    }
}

/// A combatant that left the battlefield during this combat, a dead blocker
/// or a killed damage recipient, is retained information the combat still
/// names. Its snapshot is bound before the combat is mapped, in an order
/// made of public facts alone: when it left, when it had entered the
/// battlefield, its controller and its card. `blockers_seen` is a set in
/// private-ID order, so the mapper never allocates while traversing it, and
/// the handles survive any permutation of the private allocator.
fn bind_departed(closure: &mut Closure<'_>, combat: &CombatState) -> Result<(), SimulationError> {
    let mut collector = Collector {
        engine: closure.engine,
        departed: Vec::new(),
    };
    combat
        .try_map_references(&mut collector)
        .map_err(|error| unmapped(&error))?;
    let query = closure.engine.rules_query();
    let mut departed = collector
        .departed
        .into_iter()
        .map(|id| {
            let known = query
                .last_known(id)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let (entered, controller) = match &known.object.role {
                ObjectRole::Permanent(permanent) => (
                    Some(permanent.battlefield_timestamp),
                    permanent.base_controller,
                ),
                ObjectRole::ZoneCard
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => (None, known.effective_owner),
            };
            Ok(DepartedOrder {
                left: known.observed_at,
                entered,
                controller,
                card: known
                    .object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition),
                id,
            })
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    departed.sort();
    departed.dedup_by_key(|order| order.id);
    for order in departed {
        closure.reference(&ObjectReference::LastKnown(order.id))?;
    }
    Ok(())
}

/// The public facts a departed combatant's snapshot is ordered by; the id
/// is last, a tie-break only between publicly indistinguishable objects.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct DepartedOrder {
    left: EventSeq,
    entered: Option<Timestamp>,
    controller: PlayerId,
    card: Option<CardDefId>,
    id: LastKnownId,
}

/// Walks the combat's references without binding anything, collecting the
/// retained information it names.
struct Collector<'a> {
    engine: &'a crate::MagicEngine,
    departed: Vec<LastKnownId>,
}

impl CombatMapper<CombatId, ObjectId, ObjectReference, EventSeq, BandId> for Collector<'_> {
    type Combat = ();
    type Object = ();
    type Reference = ObjectReference;
    type Event = ();
    type Band = ();
    type Error = SimulationError;
    fn combat(&mut self, _: &CombatId) -> Result<Self::Combat, Self::Error> {
        Ok(())
    }
    fn object(&mut self, _: &ObjectId) -> Result<Self::Object, Self::Error> {
        Ok(())
    }
    fn reference(&mut self, value: &ObjectReference) -> Result<Self::Reference, Self::Error> {
        let mut resumed = value.clone();
        if self
            .engine
            .rules_query()
            .resume_information_reference(&mut resumed)
            .is_some()
            && let ObjectReference::LastKnown(id) = resumed
        {
            self.departed.push(id);
        }
        Ok(value.clone())
    }
    fn event(&mut self, _: &EventSeq) -> Result<Self::Event, Self::Error> {
        Ok(())
    }
    fn band(&mut self, _: &BandId) -> Result<Self::Band, Self::Error> {
        Ok(())
    }
}

struct Mapper<'a, 'b> {
    closure: &'a mut Closure<'b>,
    events: &'a mut PaymentEvents,
    bands: BTreeMap<BandId, SemanticBandHandle>,
}

impl CombatMapper<CombatId, ObjectId, ObjectReference, EventSeq, BandId> for Mapper<'_, '_> {
    type Combat = SemanticCombatHandle;
    type Object = AnalysisHandle;
    type Reference = SemanticObjectReference;
    type Event = SemanticEvent;
    type Band = SemanticBandHandle;
    type Error = SimulationError;
    fn combat(&mut self, _: &CombatId) -> Result<Self::Combat, Self::Error> {
        Ok(SemanticCombatHandle(1))
    }
    fn object(&mut self, value: &ObjectId) -> Result<Self::Object, Self::Error> {
        self.closure.context.bound_object(*value)
    }
    fn reference(&mut self, value: &ObjectReference) -> Result<Self::Reference, Self::Error> {
        // A combatant that left the battlefield during this combat, a dead
        // blocker or a killed damage recipient, is retained information the
        // combat still names. Its snapshot is allocated here in the combat's
        // own public order, under the same visibility check as a stack
        // reference, never from history's private order.
        self.closure.reference(value)
    }
    fn event(&mut self, value: &EventSeq) -> Result<Self::Event, Self::Error> {
        self.events.bind(*value)
    }
    fn band(&mut self, value: &BandId) -> Result<Self::Band, Self::Error> {
        let next = SemanticBandHandle(self.bands.len() as u64 + 1);
        Ok(*self.bands.entry(*value).or_insert(next))
    }
}
