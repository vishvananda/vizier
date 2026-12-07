//! Look at a bounded library prefix, optionally plot one nonland, and take
//! every remaining card. The plotted incarnation uses the common plot owner.
use super::command::{faulted, rejected};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::resolve::InstantResolutionEffects;
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ObjectReference, ObjectRole, RegionPlacement, RulesSource, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

pub(super) fn handles(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::PlotLibraryTop { .. }
        )]
    )
}

fn instruction(engine: &MagicEngine, stack: ObjectId) -> Option<(PlayerId, u16)> {
    let object = engine.state.active_object(stack)?;
    let (player, program) = match &object.role {
        ObjectRole::Spell(spell) => (spell.controller, spell.program),
        ObjectRole::StackAbility(ability) => (ability.controller, ability.program),
        _ => return None,
    };
    let program = engine.pack.catalog().program(program)?;
    program.operations.iter().find_map(|operation| {
        let Operation::ApplyAction {
            kind: ActionKind::PlotLibraryTop,
            item_bound,
            ..
        } = operation
        else {
            return None;
        };
        Some((player, *item_bound))
    })
}

fn top(engine: &MagicEngine, player: PlayerId, count: u16) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .rev()
        .take(usize::from(count))
        .copied()
        .collect()
}

pub(super) fn visible_region_objects(
    engine: &MagicEngine,
    stack: ObjectId,
    region: crate::state::RegionId,
) -> Option<Vec<ObjectId>> {
    let (player, count) = instruction(engine, stack)?;
    (engine.location(ZoneKind::Library, Some(player)).region == region).then(|| {
        // Visible zone cards follow the native region's bottom-to-top order.
        let mut cards = top(engine, player, count);
        cards.reverse();
        cards
    })
}

pub(super) fn decision_player(engine: &MagicEngine, stack: ObjectId) -> Option<PlayerId> {
    instruction(engine, stack).map(|(player, _)| player)
}

pub(super) fn current_inspected_order(
    engine: &MagicEngine,
    stack: ObjectId,
) -> Option<(PlayerId, PlayerId, Vec<ObjectId>)> {
    let (player, count) = instruction(engine, stack)?;
    Some((player, player, top(engine, player, count)))
}

pub(super) fn current_candidates(engine: &MagicEngine, stack: ObjectId) -> Option<Vec<ObjectId>> {
    let (player, count) = instruction(engine, stack)?;
    Some(
        top(engine, player, count)
            .into_iter()
            .filter(|object| {
                engine
                    .card_definition(*object)
                    .is_some_and(|definition| !engine.pack.is_land(definition))
            })
            .collect(),
    )
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
) -> MagicOutcome {
    let Some((player, _)) = instruction(engine, stack) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(candidates) = current_candidates(engine, stack) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if candidates.is_empty() {
        return finish(engine, meta, stack, None);
    }
    engine.suspend_spell_resolution_for_object_choice(meta, stack, player, candidates)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let Some((player, count)) = instruction(engine, stack) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if selected.is_some_and(|object| {
        current_candidates(engine, stack).is_none_or(|candidates| !candidates.contains(&object))
    }) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let cards = top(engine, player, count);
    let mut effects = InstantResolutionEffects {
        mutations: vec![super::resolve::start_resolving(engine, stack)],
        ..Default::default()
    };
    let source = RulesSource::Object(ObjectReference::Live(stack));
    match super::knowledge::objects_mutation(engine.rules_query(), &source, player, &cards) {
        Ok(Some(event)) => effects.mutations.push(event),
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    if let Some(card) = selected {
        let program = match &engine.state.active_object(stack).expect("stack").role {
            ObjectRole::Spell(spell) => spell.program,
            ObjectRole::StackAbility(ability) => ability.program,
            _ => return faulted(EngineFault::StackObject),
        };
        let Some(id) = engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .ok()
            .and_then(|mut ids| ids.pop())
        else {
            return faulted(EngineFault::EffectIdentity);
        };
        let (permission, request) = super::plot::mark(engine.rules_query(), card, program, id);
        effects.mutations.push(permission);
        effects.before_zone_change_batches.push(vec![request]);
    }
    effects.requests.extend(
        cards
            .into_iter()
            .filter(|card| Some(*card) != selected)
            .map(|card| {
                ZoneChangeRequest::move_to(
                    card,
                    engine.state.active_game_id(),
                    engine.location(ZoneKind::Hand, Some(player)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
            }),
    );
    engine.finish_instant(meta, stack, effects)
}
