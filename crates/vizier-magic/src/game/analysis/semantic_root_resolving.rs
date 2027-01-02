#![forbid(clippy::wildcard_enum_match_arm)]
//! Stage the public stack-resolution identity as a root fact, not cursor history.

use super::{
    RootBinder, SemanticEffectBinder, SemanticParticipation, SemanticReferenceGraph, SemanticSetup,
    SimulationError, setup_error,
};
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectReference, PriorityState, RegionPlacement, ZoneKind,
};
use crate::{AnalysisHandle, SemanticCostSource, SemanticObjectReference};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::ObjectId;

pub(super) fn start_departing(
    setup: &mut SemanticSetup,
    object: ObjectId,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let observed_start = bind_start(binder)?;
    let engine = setup.engine();
    if engine.active_flow().stack.resolving.is_some()
        || engine
            .rules_query()
            .object(object)
            .is_none_or(|state| state.location != engine.location(ZoneKind::Stack, None))
    {
        return Err(SimulationError::InvalidObservation);
    }
    setup
        .stage(vec![MagicEventKind::StackResolvingChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: None,
            after: Some(object),
            observed_start,
            observed_draw_floor: binder.graph.resolving_draw_floor,
            illegal_slots: binder.graph.resolving_illegal_slots.clone(),
        }])
        .map_err(setup_error)
}

/// Where a history visit to `location` stands. No history records a place on
/// the stack, and nothing but a spell cast during the resolution may stand
/// above the resolving object, so an earlier visit stands below it.
pub(super) fn visit_placement(
    engine: &crate::MagicEngine,
    location: ObjectLocation,
) -> RegionPlacement {
    if engine.active_flow().stack.resolving.is_some()
        && location == engine.location(ZoneKind::Stack, None)
    {
        RegionPlacement::Bottom
    } else {
        RegionPlacement::Top
    }
}

pub(super) fn install(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let observed_start = bind_start(binder)?;
    match graph.resolving {
        None => engine_resolving_absent(setup),
        Some(crate::SemanticResolvingReference::Ability(handle)) => {
            let snapshot = binder
                .abilities
                .get(&handle)
                .ok_or(SimulationError::InvalidObservation)?;
            (setup.engine().active_flow().stack.resolving
                == Some(ObjectReference::LastKnown(*snapshot))
                && setup.engine().active_flow().stack.resolving_since == observed_start
                && setup.engine().active_flow().stack.resolving_draw_floor
                    == graph.resolving_draw_floor
                && setup.engine().active_flow().stack.illegal_slots
                    == graph.resolving_illegal_slots)
                .then_some(())
                .ok_or(SimulationError::InvalidObservation)
        }
        Some(crate::SemanticResolvingReference::Object(SemanticObjectReference::Snapshot(
            handle,
        ))) => {
            let snapshot = binder
                .snapshots
                .get(&handle)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            (setup.engine().active_flow().stack.resolving
                == Some(ObjectReference::LastKnown(*snapshot))
                && setup.engine().active_flow().stack.resolving_since == observed_start
                && setup.engine().active_flow().stack.resolving_draw_floor
                    == graph.resolving_draw_floor
                && setup.engine().active_flow().stack.illegal_slots
                    == graph.resolving_illegal_slots)
                .then_some(())
                .ok_or(SimulationError::InvalidObservation)
        }
        Some(crate::SemanticResolvingReference::Object(SemanticObjectReference::Present(
            handle,
        ))) => install_live(setup, graph, binder, handle, observed_start),
    }
}

fn bind_start(
    binder: &mut RootBinder<'_>,
) -> Result<Option<crate::state::Timestamp>, SimulationError> {
    let graph = binder.graph;
    if graph.resolving.is_some() != graph.resolving_since.is_some()
        || graph.resolving.is_some() != graph.resolving_draw_floor.is_some()
    {
        return Err(SimulationError::InvalidObservation);
    }
    graph
        .resolving_since
        .map(|time| binder.timestamp(time))
        .transpose()
}

fn install_live(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &RootBinder<'_>,
    handle: crate::AnalysisHandle,
    observed_start: Option<crate::state::Timestamp>,
) -> Result<(), SimulationError> {
    if graph.stack.iter().any(|entry| {
        entry.spell.as_ref().is_some_and(|spell| {
            spell.handle != entry.object || spell.references != entry.references
        })
    }) {
        return Err(SimulationError::InvalidObservation);
    }
    engine_resolving_absent(setup)?;
    let object = *binder
        .objects
        .get(&handle)
        .ok_or(SimulationError::InvalidObservation)?;
    let index = graph
        .stack
        .iter()
        .position(|entry| entry.object == handle)
        .ok_or(SimulationError::InvalidObservation)?;
    let above = &graph.stack[index + 1..];
    let engine = setup.engine();
    let mut events = vec![MagicEventKind::StackResolvingChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: None,
        after: Some(object),
        observed_start,
        observed_draw_floor: graph.resolving_draw_floor,
        illegal_slots: graph.resolving_illegal_slots.clone(),
    }];
    if !above.is_empty() {
        use crate::game::resolution_evaluation::exile_play;
        let above = above
            .iter()
            .map(|entry| binder.objects.get(&entry.object).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or(SimulationError::InvalidObservation)?;
        let source = graph
            .draw_cast_source
            .as_ref()
            .filter(|source| source.source == handle && !source.copied);
        // After an offer closes, the resolution can still wait for a later
        // choice. The spells that it cast are those of its controller.
        let player = source
            .map(|source| source.player)
            .or_else(|| engine.rules_query().controller(object));
        let casts = player.is_some_and(|player| {
            source.is_some() && exile_play::proves_suspended_casts(engine, object, player, &above)
                || exile_play::proves_offered_casts(engine, object, player, &above)
        });
        // A game that ends in a wait keeps the resolving object and its
        // copies where they were, and no player has a choice left.
        let playing = graph
            .players
            .iter()
            .filter(|player| matches!(player.participation, SemanticParticipation::Playing))
            .count();
        if !(graph.pending || playing < 2)
            || graph.priority != crate::SemanticPriorityState::Unavailable
            || !(casts
                || crate::game::demonstrate_copy::proves_own_copy(engine, object, &above)
                || crate::game::resolution_evaluation::stack_copy::proves_own_copies(
                    engine, object, &above,
                ))
        {
            return Err(SimulationError::InvalidObservation);
        }
        if engine.active_flow().priority != PriorityState::Unavailable {
            events.push(MagicEventKind::PriorityChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: engine.active_flow().priority.clone(),
                after: PriorityState::Unavailable,
            });
        }
    }
    setup.stage(events).map_err(super::setup_error)
}

fn engine_resolving_absent(setup: &SemanticSetup) -> Result<(), SimulationError> {
    setup
        .engine()
        .active_flow()
        .stack
        .resolving
        .is_none()
        .then_some(())
        .ok_or(SimulationError::InvalidObservation)
}

#[derive(Default)]
pub(super) struct StagedSpells {
    pub placed: BTreeSet<AnalysisHandle>,
    pub history_witnesses: BTreeMap<AnalysisHandle, ObjectId>,
}

/// Bind ready physical spells or reserve their physical witness for history
/// construction when a recast needs a retained source before it can stand.
pub(super) fn bind_ready_spells(
    setup: &mut SemanticSetup,
    witnesses: &mut std::collections::BTreeMap<
        vizier_core::PlayerId,
        std::collections::VecDeque<ObjectId>,
    >,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    completion: super::cost_root::RootCompletion<'_>,
    relocated: &BTreeSet<AnalysisHandle>,
    staged: &mut StagedSpells,
) -> Result<(), SimulationError> {
    let graph = binder.graph;
    let mut deferred = std::collections::BTreeMap::new();
    for entry in &graph.stack {
        let Some(spell) = &entry.spell else { continue };
        if staged.placed.contains(&entry.object) {
            continue;
        }
        let offset = deferred.entry(spell.owner).or_insert(0usize);
        // These shapes require additional native construction dependencies.
        // Their existing installer remains the authority once histories bind.
        if super::opaque::cost_row(completion, spell) || super::derived::is_virtual(spell) {
            continue;
        }
        let witness = witnesses
            .get(&spell.owner)
            .and_then(|queue| queue.get(*offset))
            .copied()
            .ok_or(SimulationError::InvalidObservation)?;
        // The stated zone of a cast is no record of the spell and delays nothing.
        let history = spell
            .designations
            .iter()
            .any(|record| record.kind != crate::game::cast_record::STATED_CAST_ORIGIN);
        let ready = if history || needs_final_cost_sources(spell, relocated) {
            false
        } else {
            match super::reconstruct_object_placement(
                setup.engine(),
                spell,
                witness,
                locations,
                binder,
                Some(crate::SemanticObjectReference::Present(spell.handle)),
            ) {
                Err(SimulationError::IncompleteKnowledge) => false,
                Err(error) => return Err(error),
                Ok(_) => true,
            }
        };
        if ready {
            let object = super::place(setup, spell, witness, locations, binder)?;
            if binder
                .objects
                .insert(entry.object, object)
                .is_some_and(|previous| previous != object)
            {
                return Err(SimulationError::InvalidObservation);
            }
        } else if relocated.contains(&entry.object) {
            staged.history_witnesses.insert(entry.object, witness);
        } else {
            *offset += 1;
            continue;
        }
        witnesses
            .get_mut(&spell.owner)
            .ok_or(SimulationError::InvalidObservation)?
            .remove(*offset);
        staged.placed.insert(entry.object);
    }
    Ok(())
}

/// A departed copy can name a copy that is still on the stack as the object
/// that it copied (rule 707.10). Stand such copies before the stack is
/// installed, when no history can progress without them. The result says
/// whether one was stood. Work: one pass over the stack.
pub(super) fn bind_live_copies(
    setup: &mut SemanticSetup,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    completion: super::cost_root::RootCompletion<'_>,
    staged: &mut StagedSpells,
) -> Result<bool, SimulationError> {
    let graph = binder.graph;
    let mut stood = false;
    for entry in &graph.stack {
        let Some(spell) = &entry.spell else { continue };
        if staged.placed.contains(&entry.object)
            || binder.objects.contains_key(&spell.handle)
            || super::opaque::cost_row(completion, spell)
            || !super::derived::is_virtual(spell)
        {
            continue;
        }
        match super::derived::create(setup, spell, locations, binder) {
            // It waits for a binding of its own. Nothing was staged.
            Err(SimulationError::IncompleteKnowledge) => {
                binder.objects.remove(&spell.handle);
            }
            result => {
                let object = result?;
                if binder
                    .objects
                    .insert(entry.object, object)
                    .is_some_and(|previous| previous != object)
                {
                    return Err(SimulationError::InvalidObservation);
                }
                staged.placed.insert(entry.object);
                stood = true;
            }
        }
    }
    Ok(stood)
}

/// A reconstructed successor can receive a different native identity during
/// history construction. Lock the spell's receipt after those bindings settle.
fn needs_final_cost_sources(spell: super::Row<'_>, relocated: &BTreeSet<AnalysisHandle>) -> bool {
    if relocated.is_empty() {
        return false;
    }
    let Some(paid) = &spell.references.paid_cost else {
        return false;
    };
    let moves = |source: &SemanticCostSource| match source {
        SemanticCostSource::Object(SemanticObjectReference::Present(handle)) => {
            *handle != spell.handle && relocated.contains(handle)
        }
        SemanticCostSource::Object(SemanticObjectReference::Snapshot(_))
        | SemanticCostSource::Ability(_)
        | SemanticCostSource::Rule(_)
        | SemanticCostSource::Format(_) => false,
    };
    paid.payment.payments.iter().any(|row| moves(&row.source))
        || paid.locked.as_ref().is_some_and(|locked| {
            locked
                .try_map_sources(|source| if moves(source) { Err(()) } else { Ok(()) })
                .is_err()
        })
}

/// Rebind early-staged choices after histories restore current incarnations.
pub(super) fn restore_spell_choices(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    staged: &std::collections::BTreeSet<crate::AnalysisHandle>,
) -> Result<(), SimulationError> {
    for entry in &graph.stack {
        if !staged.contains(&entry.object) {
            continue;
        }
        let row = entry
            .spell
            .as_ref()
            .ok_or(SimulationError::InvalidObservation)?;
        let object = *binder
            .objects
            .get(&entry.object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let placement = super::reconstruct_object_placement(
            setup.engine(),
            row,
            object,
            locations,
            binder,
            Some(crate::SemanticObjectReference::Present(entry.object)),
        )?;
        let current = setup
            .engine()
            .rules_query()
            .object(object)
            .ok_or(SimulationError::InvalidObservation)?;
        let (crate::state::ObjectRole::Spell(before), crate::state::ObjectRole::Spell(after)) =
            (&current.role, placement.role)
        else {
            return Err(SimulationError::InvalidObservation);
        };
        // Snapshot construction may replace a current target's witness.
        // Rebind only choices, retaining the spell's original construction anchors.
        if before.choices != after.choices {
            let event = MagicEventKind::StackChoicesChanged {
                object,
                before: Box::new(before.choices.clone()),
                after: Box::new(after.into_inner().choices),
            };
            setup.stage(vec![event]).map_err(setup_error)?;
        }
    }
    Ok(())
}

/// Restore exact public stack order after constructing dependency-bound entries.
pub(super) fn restore_stack_order(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &RootBinder<'_>,
) -> Result<(), SimulationError> {
    let objects = graph
        .stack
        .iter()
        .map(|entry| {
            binder
                .objects
                .get(&entry.object)
                .copied()
                .ok_or(SimulationError::IncompleteKnowledge)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let engine = setup.engine();
    let location = engine.location(ZoneKind::Stack, None);
    let region = engine
        .active_game()
        .regions
        .get(location.region)
        .ok_or(SimulationError::InvalidObservation)?;
    if region.loose_objects == objects {
        return Ok(());
    }
    let event = MagicEventKind::RegionReordered(crate::state::RegionReorderEvent {
        game: engine.state.active_game_id(),
        region: location.region,
        before: region.loose_objects.to_vec(),
        after: objects.clone(),
        affected: objects,
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch: region
            .identity_epoch
            .checked_add(1)
            .ok_or(SimulationError::WorkBudget)?,
    });
    setup.stage(vec![event]).map_err(setup_error)
}
