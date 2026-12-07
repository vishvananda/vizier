//! Keep a bounded private inspection through selection and remainder placement.
use inspected_library_hand::Remainder;
use vizier_content_magic::{
    ProgramId, ResolutionObjectChoiceDefinition, TargetPredicate, inspected_library_hand,
};
use vizier_core::ObjectId;
use vizier_engine::region_inspection_many::choose_many_and_bury;

use super::{
    Choice, ChoiceMode, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectReference,
    RulesSource, TargetRef, faulted,
};
use crate::game::in_flight::InFlightAction;
use crate::game::query::{RulesQuery, predicate_matches};
use crate::game::resolve::InstantResolutionEffects;
use crate::state::{MagicEventKind, ObjectRole, RegionReorderEvent, ZoneKind};

#[path = "library_top_inspected_hand_order.rs"]
mod ordering;

pub(super) fn definition(
    query: RulesQuery<'_>,
    stack: ObjectId,
    instruction: (u16, Remainder),
) -> Option<&ResolutionObjectChoiceDefinition> {
    let (program, choice) = selected_choice(query, stack)?;
    let program = query.pack.catalog().program(program)?;
    (inspected_library_hand::decode(program) == Some(instruction)).then_some(choice)
}

fn selected_choice(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<(ProgramId, &ResolutionObjectChoiceDefinition)> {
    let (ability, program, choices) = match &query.object(object)?.role {
        ObjectRole::Spell(spell) => (query.spell_ability(object)?, spell.program, &spell.choices),
        ObjectRole::StackAbility(stack) => {
            let ability = query.pack.catalog().ability(stack.definition)?;
            let program =
                crate::game::triggers::selected_resolution_program(ability, stack, &stack.choices);
            (ability, program, &stack.choices)
        }
        _ => return None,
    };
    let choice = match (ability.mode_choice.as_deref(), choices.modes.as_slice()) {
        (None, []) => inspected_library_hand::choice(ability)?,
        (Some(choice), [selected]) => {
            let mode = choice
                .modes
                .iter()
                .find(|mode| mode.ordinal == selected.0)?;
            if mode.program != program {
                return None;
            }
            inspected_library_hand::mode_choice(mode)?
        }
        _ => return None,
    };
    Some((program, choice))
}

fn predicate(query: RulesQuery<'_>, stack: ObjectId) -> Option<&TargetPredicate> {
    Some(&selected_choice(query, stack)?.1.predicate)
}

fn eligible_candidates(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack: ObjectId,
) -> Option<Vec<ObjectId>> {
    let condition = predicate(query, stack)?;
    Some(
        choice
            .top
            .iter()
            .copied()
            .filter(|object| {
                predicate_matches(
                    query,
                    condition,
                    choice.controller,
                    None,
                    &TargetRef::Object(*object),
                )
            })
            .collect(),
    )
}

fn eligible(query: RulesQuery<'_>, choice: &Choice, stack: ObjectId, object: ObjectId) -> bool {
    choice.top.contains(&object)
        && predicate(query, stack).is_some_and(|condition| {
            predicate_matches(
                query,
                condition,
                choice.controller,
                None,
                &TargetRef::Object(object),
            )
        })
}

enum Stage<'a> {
    Select(Vec<ObjectId>),
    Order {
        chosen: &'a [ObjectId],
        remaining: Vec<ObjectId>,
    },
}

fn stage<'a>(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack: ObjectId,
    chosen: &'a [ObjectId],
) -> Option<Stage<'a>> {
    let ChoiceMode::InspectedHand {
        remainder,
        selected_moved,
        ..
    } = choice.mode
    else {
        return None;
    };
    let ordered = match (remainder.needs_order(), selected_moved, chosen) {
        (true, true, _) => chosen,
        // Decline has no public prefix, so retain it in the same private
        // choice prefix that distinguishes the two phases of scry.
        (true, false, [marker, remaining @ ..]) if *marker == stack => remaining,
        (_, false, _) => {
            let candidates = eligible_candidates(query, choice, stack)?;
            if !candidates.is_empty() || !remainder.needs_order() {
                return chosen.is_empty().then_some(Stage::Select(candidates));
            }
            chosen
        }
        (false, true, _) => return None,
    };
    let remaining =
        vizier_engine::search_selection::remaining(&choice.top, ordered, choice.top.len())?;
    Some(Stage::Order {
        chosen: ordered,
        remaining,
    })
}

pub(super) fn current_candidates(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    match stage(query, choice, stack, chosen)? {
        Stage::Select(candidates) => (!candidates.is_empty()).then_some(candidates),
        Stage::Order { remaining, .. } => (remaining.len() > 1).then_some(remaining),
    }
}

pub(super) fn prompt(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack: ObjectId,
    chosen: &[ObjectId],
) -> Option<&'static str> {
    let ChoiceMode::InspectedHand {
        remainder, reveal, ..
    } = choice.mode
    else {
        return None;
    };
    Some(match stage(query, choice, stack, chosen)? {
        Stage::Select(_) if reveal => "Reveal an inspected card and put it into your hand?",
        Stage::Select(_) => "Choose an inspected card to put into your hand",
        Stage::Order { .. } => match remainder {
            Remainder::Graveyard(()) => "Choose the next card to put into your graveyard",
            Remainder::ChosenBottom | Remainder::RandomBottom => {
                "Choose the next card to put on the bottom"
            }
        },
    })
}

pub(super) fn allows_decline(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack: ObjectId,
    chosen: &[ObjectId],
) -> bool {
    matches!(
        choice.mode,
        ChoiceMode::InspectedHand {
            required: false,
            ..
        }
    ) && matches!(stage(query, choice, stack, chosen), Some(Stage::Select(candidates)) if !candidates.is_empty())
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
) -> MagicOutcome {
    let Some(stage) = stage(engine.rules_query(), choice, stack, &[]) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let candidates = match stage {
        Stage::Select(candidates) if candidates.is_empty() => {
            return finish(engine, meta, stack, choice, None);
        }
        Stage::Select(candidates) => candidates,
        Stage::Order { remaining, .. } if remaining.len() <= 1 => {
            return ordering::finish(engine, meta, stack, choice, &remaining);
        }
        Stage::Order { remaining, .. } => remaining,
    };
    if matches!(
        engine
            .rules_query()
            .object(stack)
            .map(|object| &object.role),
        Some(ObjectRole::Spell(_))
    ) {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            stack,
            choice.controller,
            candidates,
        )
    } else {
        engine.suspend_resolution_for_object_choice(meta, stack, choice.controller, candidates)
    }
}

pub(super) fn answer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    let ChoiceMode::InspectedHand {
        remainder,
        required,
        ..
    } = choice.mode
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !remainder.needs_order() {
        if !chosen.is_empty()
            || (required && selected.is_none())
            || selected.is_some_and(|card| !eligible(engine.rules_query(), choice, stack, card))
        {
            return faulted(EngineFault::InvalidInFlightCursor);
        }
        return finish(engine, meta, stack, choice, selected);
    }
    match stage(engine.rules_query(), choice, stack, chosen) {
        Some(Stage::Select(candidates))
            if selected.map_or(!required, |card| candidates.contains(&card)) =>
        {
            ordering::after_selection(engine, meta, stack, choice, selected, in_flight)
        }
        Some(Stage::Order {
            chosen: ordered,
            mut remaining,
        }) => {
            let Some(selected) = selected.filter(|card| remaining.contains(card)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            remaining.retain(|card| *card != selected);
            if remaining.len() <= 1 {
                let order = ordered
                    .iter()
                    .copied()
                    .chain([selected])
                    .chain(remaining)
                    .collect::<Vec<_>>();
                return ordering::finish(engine, meta, stack, choice, &order);
            }
            let mut chosen = chosen.to_vec();
            chosen.push(selected);
            super::continue_choice(
                engine,
                stack,
                choice.controller,
                remaining,
                chosen,
                in_flight,
            )
        }
        Some(Stage::Select(_)) | None => faulted(EngineFault::InvalidInFlightCursor),
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    match plan(engine, stack, choice, selected) {
        Ok(effects) => {
            crate::game::library_top_exile::finish_resolution_instant(meta, stack, engine, effects)
        }
        Err(error) => faulted(error),
    }
}

fn plan(
    engine: &MagicEngine,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> Result<InstantResolutionEffects, EngineFault> {
    let query = engine.rules_query();
    if matches!(
        choice.mode,
        ChoiceMode::InspectedHand {
            remainder: Remainder::Graveyard(()),
            ..
        }
    ) {
        let mut effects = selection_effects(engine, stack, choice, selected)?;
        if !effects.requests.is_empty() {
            effects
                .before_zone_change_batches
                .push(std::mem::take(&mut effects.requests));
        }
        effects.requests = graveyard_requests(
            query,
            choice
                .top
                .iter()
                .copied()
                .filter(|card| Some(*card) != selected),
        )?;
        return Ok(effects);
    }
    let region = engine
        .active_game()
        .regions
        .get(choice.region)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut adapter = super::hideaway::Partition {
        engine,
        order: &region.loose_objects,
        random: None,
        region: choice.region,
    };
    let partition = choose_many_and_bury(
        &mut adapter,
        choice.top.len(),
        usize::from(selected.is_some()),
        selected.as_slice(),
    )
    .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if !partition.inspected.iter().rev().eq(choice.top.iter()) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut effects = selection_effects(engine, stack, choice, selected)?;
    effects.after.extend(adapter.random);
    let before = region
        .loose_objects
        .iter()
        .copied()
        .filter(|card| Some(*card) != selected);
    if !partition.remaining.iter().copied().eq(before.clone()) {
        effects
            .after
            .push(MagicEventKind::RegionReordered(RegionReorderEvent {
                game: query.address().game,
                region: choice.region,
                before: before.collect(),
                after: partition.remaining,
                affected: choice
                    .top
                    .iter()
                    .copied()
                    .filter(|card| Some(*card) != selected)
                    .collect(),
                before_identity_epoch: region.identity_epoch,
                after_identity_epoch: region
                    .identity_epoch
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?,
            }));
    }
    Ok(effects)
}

fn selection_effects(
    engine: &MagicEngine,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> Result<InstantResolutionEffects, EngineFault> {
    let query = engine.rules_query();
    let mut effects = InstantResolutionEffects {
        mutations: crate::game::resolve::resolving_mutations(engine, stack),
        ..InstantResolutionEffects::default()
    };
    let ChoiceMode::InspectedHand { reveal, .. } = choice.mode else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    effects
        .mutations
        .extend(crate::game::knowledge::inspected_then_revealed(
            query,
            &RulesSource::Object(ObjectReference::Live(stack)),
            choice.controller,
            &choice.top,
            if reveal { selected } else { None },
        )?);
    if let Some(card) = selected {
        let owner = query
            .owner(card)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let request = crate::game::zone_move::plan(
            query,
            &TargetRef::Object(card),
            query.location(ZoneKind::Hand, Some(owner)),
            owner,
        )?
        .ok_or(EngineFault::InvalidResolutionEffect)?;
        effects.requests.push(request);
    }
    Ok(effects)
}

fn graveyard_requests(
    query: RulesQuery<'_>,
    ordered: impl IntoIterator<Item = ObjectId>,
) -> Result<Vec<crate::state::ZoneChangeRequest>, EngineFault> {
    ordered
        .into_iter()
        .map(|card| {
            let owner = query
                .owner(card)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            crate::game::zone_move::plan(
                query,
                &TargetRef::Object(card),
                query.location(ZoneKind::Graveyard, Some(owner)),
                owner,
            )?
            .ok_or(EngineFault::InvalidResolutionEffect)
        })
        .collect()
}

#[cfg(test)]
#[path = "library_top_inspected_hand_tests.rs"]
mod tests;
