//! Exact public control acquisition history, using only committed transitions.
use std::collections::BTreeMap;

use crate::state::{
    CharacteristicRules, GameInstanceId, HistoryFactKind, HistoryObservation,
    HistoryObservationKind, HistorySpan, MagicState, ObjectReference, ObjectRole,
    derive_controller,
};
use vizier_core::{ObjectId, PlayerId};

use super::super::query::RulesQuery;
use crate::{CardPack, EngineFault};

#[path = "control_acquisition_scope.rs"]
pub(in crate::game) mod scope;

type Snapshot = BTreeMap<ObjectId, Option<PlayerId>>;

fn derived_controllers(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Snapshot, EngineFault> {
    state
        .objects()
        .iter()
        .filter(|(_, object)| matches!(object.role, ObjectRole::Permanent(_)))
        .map(|(id, _)| {
            let controller = derive_controller(state, pack.catalog(), rules, id)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok((id, controller))
        })
        .collect()
}

fn observations(
    state: &MagicState,
    before: &Snapshot,
    after: &Snapshot,
) -> BTreeMap<GameInstanceId, Vec<HistoryObservation>> {
    let mut observed = BTreeMap::<_, Vec<_>>::new();
    for (object, controller) in after {
        let Some(controller) = controller else {
            continue;
        };
        if before.get(object) == Some(&Some(*controller)) {
            continue;
        }
        let Some(object) = state.objects().get(*object) else {
            continue;
        };
        let Some(context) = state.active_or_enclosing_flow(object.game) else {
            continue;
        };
        observed
            .entry(object.game)
            .or_default()
            .push(HistoryObservation {
                flow: context.address().flow,
                turn: context.flow().turn.turn,
                kind: HistoryObservationKind::PermanentAcquired {
                    permanent: ObjectReference::Live(object.id),
                    controller: *controller,
                },
            });
    }
    observed
}

pub(in crate::game) fn acquired_this_turn(
    query: RulesQuery<'_>,
    object: &ObjectReference,
    player: PlayerId,
) -> Option<bool> {
    let object = query.reference_object(object)?;
    query.player(player)?;
    Some(query.active_game().rules_history.facts.iter().any(|fact| {
        fact.flow == query.address().flow
            && fact.turn == query.active_flow().turn.turn
            && fact.span == HistorySpan::Turn
            && matches!(&fact.kind, HistoryFactKind::PermanentAcquired { permanent, controller }
                if *controller == player
                    && query.reference_object(permanent).is_some_and(|record| record.id == object.id))
    }))
}

pub(in crate::game) const RULE: crate::state::RuleTag = crate::state::RuleTag(110_002);

pub(in crate::game) fn enabled(pack: &CardPack, event: &crate::state::CommittedEvent) -> bool {
    use crate::state::{MagicEventKind, RulesSource};
    pack.tracks_control_acquisition()
        && event.provenance.source != RulesSource::Rule(crate::game::puzzle::SETUP_RULE)
        && !matches!(
            event.kind,
            MagicEventKind::RulesHistoryChanged { .. } | MagicEventKind::RulesHistoryAppended { .. }
        )
}

pub(in crate::game) fn is_marker(event: &crate::state::CommittedEvent) -> bool {
    use crate::state::RulesSource;
    event.provenance.source == RulesSource::Rule(RULE)
}

pub(in crate::game) fn follows(
    source: &crate::state::CommittedEvent,
    marker: &crate::state::CommittedEvent,
) -> bool {
    use crate::state::{CauseRef, MagicEventKind};
    is_marker(marker)
        && matches!(
            marker.kind,
            MagicEventKind::RulesHistoryChanged { .. } | MagicEventKind::RulesHistoryAppended { .. }
        )
        && marker.provenance.parent == Some(source.sequence)
        && marker.provenance.cause == CauseRef::Event(source.sequence)
        && marker.provenance.transaction == source.provenance.transaction
}

pub(in crate::game) fn changes(
    state: &MagicState,
    observations: BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
) -> Result<Vec<crate::state::MagicEventKind>, EngineFault> {
    let mut changes = Vec::new();
    for (game, observations) in observations {
        let instance = state
            .instances
            .get(game)
            .ok_or(EngineFault::ZoneTriggerRegion)?;
        let current = &instance.rules_history;
        match current
            .plan_append(&observations)
            .map_err(|_| EngineFault::ProgramEvaluation)?
        {
            Some(added) => {
                if !added.is_empty() {
                    changes.push(crate::state::MagicEventKind::RulesHistoryAppended {
                        game,
                        added,
                    });
                }
            }
            None => {
                let before = current.clone();
                let mut after = before.clone();
                for observation in observations {
                    after
                        .observe(&observation)
                        .map_err(|_| EngineFault::ProgramEvaluation)?;
                }
                if after != before {
                    changes.push(crate::state::MagicEventKind::RulesHistoryChanged {
                        game,
                        before,
                        after,
                    });
                }
            }
        }
    }
    Ok(changes)
}

pub(in crate::game) fn stage(
    transaction: &mut crate::state::EventTransaction<'_>,
    context: &super::super::command::BoundaryContext<'_>,
    event: &crate::state::CommittedEvent,
) -> Result<
    (
        Vec<crate::state::CommittedEvent>,
        Vec<crate::game::triggers::ObservedTrigger>,
    ),
    EngineFault,
> {
    let before = scope::before(transaction.state(), context.pack, context.rules, event)?;
    stage_observed(transaction, context, event, before.as_ref())
}

pub(in crate::game) fn stage_observed(
    transaction: &mut crate::state::EventTransaction<'_>,
    context: &super::super::command::BoundaryContext<'_>,
    event: &crate::state::CommittedEvent,
    before: Option<&scope::Before>,
) -> Result<
    (
        Vec<crate::state::CommittedEvent>,
        Vec<crate::game::triggers::ObservedTrigger>,
    ),
    EngineFault,
> {
    transaction
        .stage(event)
        .map_err(|error| super::super::command::event_apply((error, &event.kind)))?;
    let mut door_observations = Vec::new();
    crate::game::room::collect_door_event(
        transaction.state(),
        context.pack,
        context.rules,
        event,
        &mut door_observations,
    )?;
    let Some(before) = before else {
        return Ok((Vec::new(), door_observations));
    };
    let markers = stage_history(transaction, context, event, before)?;
    Ok((markers, door_observations))
}

#[cold]
fn stage_history(
    transaction: &mut crate::state::EventTransaction<'_>,
    context: &super::super::command::BoundaryContext<'_>,
    event: &crate::state::CommittedEvent,
    before: &scope::Before,
) -> Result<Vec<crate::state::CommittedEvent>, EngineFault> {
    use crate::state::{CauseRef, RulesSource};
    let state = transaction.state();
    let observed = scope::after(state, context.pack, context.rules, before)?;
    let mut events = Vec::new();
    for mutation in changes(state, observed)? {
        let marker = super::super::command::boundary_event(
            transaction.state(),
            RulesSource::Rule(RULE),
            CauseRef::Event(event.sequence),
            Some(event.sequence),
            mutation,
        );
        transaction
            .stage(&marker)
            .map_err(super::super::command::event_apply)?;
        events.push(marker);
    }
    Ok(events)
}
