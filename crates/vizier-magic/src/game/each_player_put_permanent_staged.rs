//! Retain the one revealed hand card whose entry still needs choices.

use super::{
    EngineFault, InitialMutation, InitialPlan, MagicCommandMeta, MagicEngine, MagicEventKind,
    MagicOutcome, MagicState, ObjectId, ObjectReference, ObjectRole, Offer, Round, STAGED_ENTRY,
    SpellState, Visit, ZoneChangeRequest, faulted, is_spell, next_offer, request,
    seats_from_controller, settle_visit,
};
use crate::game::resolution_evaluation::sequential_entry;
use crate::state::{CommittedEvent, StackChoices};

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    spell: &SpellState,
    selected: ObjectId,
) -> MagicOutcome {
    let before = spell.choices.clone();
    if before.variables.contains_key(&STAGED_ENTRY) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let mut after = before.clone();
    after.ordered_objects.push(ObjectReference::Live(selected));
    after.variables.insert(STAGED_ENTRY, 1.into());
    sequential_entry::begin(
        engine,
        meta,
        stack,
        InitialPlan {
            lifelink: Vec::new(),
            mutations: vec![
                InitialMutation::Reveal(selected),
                InitialMutation::Events(vec![MagicEventKind::StackChoicesChanged {
                    object: stack,
                    before: Box::new(before),
                    after: Box::new(after),
                }]),
            ],
            mana_activations: Vec::new(),
        },
    )
}

pub(in crate::game) fn staged_request(
    engine: &MagicEngine,
    stack: ObjectId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some((_, offer, selected)) = staged_selection(engine, stack)? else {
        return Ok(None);
    };
    request(engine, selected, offer.player)
}

pub(in crate::game) fn public_entry_receipt(
    engine: &MagicEngine,
    stack: ObjectId,
    choices: &StackChoices,
) -> Option<StackChoices> {
    let (spell, _, _) = staged_selection(engine, stack).ok()??;
    if &spell.choices != choices {
        return None;
    }
    let mut original = choices.clone();
    original.ordered_objects.pop();
    original.variables.remove(&STAGED_ENTRY);
    Some(original)
}

fn staged_selection(
    engine: &MagicEngine,
    stack: ObjectId,
) -> Result<Option<(&SpellState, Offer, ObjectId)>, EngineFault> {
    let Some(ObjectRole::Spell(spell)) =
        engine.state.active_object(stack).map(|object| &object.role)
    else {
        return Ok(None);
    };
    let Some(mark) = spell.choices.variables.get(&STAGED_ENTRY) else {
        return Ok(None);
    };
    if mark.get() != 1 || !is_spell(engine, stack) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let Some(ObjectReference::Live(selected)) = spell.choices.ordered_objects.last() else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let seats = seats_from_controller(engine, spell.controller)?;
    let round = Round::from_spell(spell, seats.len())?;
    let offer =
        next_offer(engine, stack, &seats, round.next).ok_or(EngineFault::InvalidInFlightChoices)?;
    let query = engine.rules_query();
    if !query.is_resolving_object(stack) || !offer.spec.candidates.contains(selected) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Some((spell, offer, *selected)))
}

pub(in crate::game) fn complete_staged_visit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    initial: InitialPlan,
    state: MagicState,
    events: &[CommittedEvent],
) -> MagicOutcome {
    let result = complete_staged_visit_checked(engine, meta, stack, initial, state, events);
    result.unwrap_or_else(faulted)
}

fn complete_staged_visit_checked(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    initial: InitialPlan,
    state: MagicState,
    events: &[CommittedEvent],
) -> Result<MagicOutcome, EngineFault> {
    let (spell, offer, selected) =
        staged_selection(engine, stack)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    let request =
        request(engine, selected, offer.player)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    let seats = seats_from_controller(engine, spell.controller)?;
    let mut round = Round::from_spell(spell, seats.len())?;
    round.arrived |=
        crate::game::command::conditional_zone_move_successor(events, &request, false).is_some();
    let spell = spell.clone();
    settle_visit(
        engine,
        meta,
        stack,
        &spell,
        &seats,
        Visit {
            round,
            seat: offer.seat,
            initial,
            next_state: Some(state),
            staged: true,
        },
    )
}
