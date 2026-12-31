use vizier_content_magic::AbilityDefId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ScheduleBoundaryKind;

use super::command::faulted;
use super::evaluator::{ProgramCapture, ProgramEffect};
use super::in_flight::InFlightAction;
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{
    MagicEventKind, ObjectLocation, ObjectReference, PerformedKeywordAction, RegionId,
    RegionReorderEvent, RulesSource, SpellState, StackAbilityState, TargetRef,
};

#[path = "library_top_choice_plan.rs"]
mod choice_plan;
use choice_plan::choice_from_effects;
pub(super) use choice_plan::handles;

#[path = "library_top_cloak.rs"]
mod cloak;
#[path = "hideaway.rs"]
pub(in crate::game) mod hideaway;
#[path = "library_top_inspected_hand.rs"]
mod inspected_hand;
#[path = "library_top_manifest_dread.rs"]
mod manifest_dread;
#[path = "library_top_move_one.rs"]
mod move_one;
#[path = "library_top_optional_shuffle.rs"]
mod optional_shuffle;
#[path = "library_top_inspected_placement.rs"]
mod placement;

#[path = "library_top_scry.rs"]
pub(in crate::game) mod scry;
#[path = "library_top_surveil.rs"]
mod surveil;
#[path = "library_top_surveil_plan.rs"]
mod surveil_plan;
pub(super) use surveil_plan::plan as surveil_plan;
pub(super) use surveil_plan::{SurveilSelection, receipt as surveil_receipt};

#[cfg(test)]
pub(super) fn assert_manifest_dread_regressions() {
    manifest_dread::assert_manifest_dread_regressions();
}

#[cfg(test)]
pub(super) fn assert_surveil_choice_sequences() {
    surveil::assert_surveil_choice_sequences();
}

struct Choice {
    controller: PlayerId,
    target: PlayerId,
    region: RegionId,
    count: u16,
    top: Vec<ObjectId>,
    mode: ChoiceMode,
    schedule: Option<Schedule>,
}

#[derive(Clone)]
struct Schedule {
    ability: AbilityDefId,
    boundary: ScheduleBoundaryKind,
    captures: Vec<ProgramCapture>,
}

#[derive(Clone, Copy)]
enum ChoiceMode {
    Hideaway,
    Cloak {
        take: u16,
    },
    CloakHand,
    /// Look at the top cards and put them all back in a chosen order,
    /// optionally having the library's owner shuffle afterward.
    Reorder {
        shuffle: bool,
    },
    /// Look at the top cards without changing their order, optionally
    /// shuffling the library afterward.
    Inspect,
    /// Manifest one inspected card, then bury the rest.
    ManifestFromInspectedLibraryTop,
    /// Take one of the looked-at cards to `destination` and order the rest.
    MoveOne {
        destination: ObjectLocation,
    },
    /// Offer a matching card placement first, then bottom placement if declined.
    InspectedPlacement {
        can_enter: bool,
        tapped: bool,
        fallback: vizier_content_magic::inspected_top_placement::Fallback,
    },
    InspectedHand {
        remainder: vizier_content_magic::inspected_library_hand::Remainder,
        selected_moved: bool,
        required: bool,
        reveal: bool,
    },
    /// The selected card has already left the inspected library prefix.
    OrderAfterMove,
    /// Put any of the inspected cards on the bottom, then order the rest on top.
    Scry,
    /// Move any subset to the graveyard, then order the remaining cards.
    MoveAny {
        destination: ObjectLocation,
        marker: ObjectId,
    },
}

enum Progress {
    MoveOne(Vec<ObjectId>),
    MoveAny(Vec<ObjectId>),
    Order(Vec<ObjectId>),
    Shuffle,
    InspectShuffle,
    Finish,
    Complete,
    ScryBottom(Vec<ObjectId>),
    ScryTop(Vec<ObjectId>),
    FinishMoveAny,
}

fn choice(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<Choice> {
    let object = engine.object(stack_object)?;
    let (ability, program_id, choices, controller, source, parameters) = match &object.role {
        crate::state::ObjectRole::Spell(spell) => {
            let ability = engine.spell_ability(stack_object)?;
            if super::triggers::awaits_modes(ability, &spell.choices) {
                return None;
            }
            let (program, _) = engine.pack.verified_program(spell.program)?;
            let parameters = super::resolve::spell_program_inputs(
                program,
                ability,
                &spell.choices,
                spell.controller,
            )?;
            (
                ability,
                spell.program,
                &spell.choices,
                spell.controller,
                ObjectReference::Live(stack_object),
                parameters,
            )
        }
        crate::state::ObjectRole::StackAbility(stack) => {
            let ability = engine.pack.catalog().ability(stack.definition)?;
            if super::triggers::awaits_modes(ability, &stack.choices) {
                return None;
            }
            let selected_program =
                super::triggers::selected_resolution_program(ability, stack, &stack.choices);
            let (program, _) = engine.pack.verified_program(selected_program)?;
            let parameters = super::triggers::stack_parameters(
                engine,
                program,
                ability,
                stack,
                &crate::state::StackChoices::default(),
                None,
            )?;
            (
                ability,
                selected_program,
                &stack.choices,
                stack.controller,
                stack.source.clone(),
                parameters,
            )
        }
        _ => return None,
    };
    let (program, verification) = engine.pack.verified_program(program_id)?;
    let has_reorder =
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ReorderRegionTop,
            ));
    let has_inspect_shuffle =
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::InspectLibraryTop,
            ))
            && program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::MayShuffleLibrary,
                ));
    let has_cloak =
        vizier_content_magic::cloak_program::decode(program).is_some_and(|instruction| {
            matches!(
                instruction.procedure,
                vizier_rules::CloakProcedure::Hand
                    | vizier_rules::CloakProcedure::InspectedLibraryTop
            )
        });
    let has_inspected_placement =
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ChooseInspectedLibraryTopPlacement,
            ));
    let has_inspected_hand =
        vizier_content_magic::inspected_library_hand::decode(program).is_some();
    if !has_inspected_hand
        && !has_cloak
        && !has_inspected_placement
        && !has_reorder
        && !has_inspect_shuffle
        && !program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::Hideaway,
            ))
        && !program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ManifestFromInspectedLibraryTop,
            ))
    {
        return None;
    }
    let effects = super::evaluator::evaluate_verified(
        &AbilityTargetQueries {
            observation: super::query::TargetObservation::default(),
            query: engine,
            ability: ability.id,
            groups: &ability.targets,
            choices,
            source_controller: controller,
            source,
            variables: Some(&choices.variables),
            settled: None,
        },
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    choice_from_effects(engine, &effects, stack_object)
}

fn progress(choice: &Choice, chosen: &[ObjectId]) -> Option<Progress> {
    if matches!(choice.mode, ChoiceMode::Scry) {
        return None;
    }
    if let ChoiceMode::MoveAny { marker, .. } = choice.mode {
        return progress_move_any(&choice.top, chosen, marker);
    }
    if chosen.len() > choice.top.len()
        || chosen.iter().any(|object| !choice.top.contains(object))
        || chosen
            .iter()
            .enumerate()
            .any(|(index, object)| chosen[..index].contains(object))
    {
        return None;
    }
    let remaining = choice
        .top
        .iter()
        .copied()
        .filter(|object| !chosen.contains(object))
        .collect::<Vec<_>>();
    match choice.mode {
        ChoiceMode::Reorder { shuffle } => {
            if choice.top.len() <= 1 || chosen.len() == choice.top.len() {
                Some(if shuffle {
                    Progress::Shuffle
                } else {
                    Progress::Finish
                })
            } else {
                (remaining.len() >= 2).then_some(Progress::Order(remaining))
            }
        }
        ChoiceMode::Inspect => chosen.is_empty().then_some(Progress::InspectShuffle),
        ChoiceMode::CloakHand => chosen.is_empty().then_some(Progress::MoveOne(remaining)),
        ChoiceMode::Cloak { take } => (chosen.len() < usize::from(take).min(choice.top.len()))
            .then_some(Progress::MoveOne(remaining)),
        ChoiceMode::Hideaway | ChoiceMode::ManifestFromInspectedLibraryTop => chosen
            .is_empty()
            .then(|| Progress::MoveOne(choice.top.clone())),
        ChoiceMode::MoveOne { .. } => {
            if chosen.is_empty() {
                Some(Progress::MoveOne(choice.top.clone()))
            } else if chosen.len() == choice.top.len() {
                Some(Progress::Complete)
            } else {
                (remaining.len() >= 2).then_some(Progress::Order(remaining))
            }
        }
        ChoiceMode::OrderAfterMove => {
            if remaining.is_empty() {
                Some(Progress::Complete)
            } else {
                (remaining.len() >= 2).then_some(Progress::Order(remaining))
            }
        }
        ChoiceMode::InspectedPlacement { .. }
        | ChoiceMode::InspectedHand { .. }
        | ChoiceMode::Scry => {
            unreachable!("phased library choice handled separately")
        }
        ChoiceMode::MoveAny { .. } => unreachable!("handled above"),
    }
}

fn scry_progress(choice: &Choice, stack_object: ObjectId, chosen: &[ObjectId]) -> Option<Progress> {
    let marker = chosen.iter().position(|object| *object == stack_object);
    let (bottom, ordered_top) = match marker {
        Some(index) => (&chosen[..index], &chosen[index + 1..]),
        None => (chosen, &[][..]),
    };
    let selected = bottom
        .iter()
        .chain(ordered_top.iter())
        .copied()
        .collect::<Vec<_>>();
    if selected.len() > choice.top.len()
        || selected.iter().any(|object| !choice.top.contains(object))
        || selected
            .iter()
            .enumerate()
            .any(|(index, object)| selected[..index].contains(object))
    {
        return None;
    }
    let remaining = choice
        .top
        .iter()
        .copied()
        .filter(|object| !selected.contains(object))
        .collect::<Vec<_>>();
    if marker.is_none() {
        let mut candidates = remaining;
        candidates.push(stack_object);
        Some(Progress::ScryBottom(candidates))
    } else if remaining.len() >= 2 {
        Some(Progress::ScryTop(remaining))
    } else {
        Some(Progress::Complete)
    }
}

fn progress_move_any(top: &[ObjectId], chosen: &[ObjectId], marker: ObjectId) -> Option<Progress> {
    let marker_index = chosen.iter().position(|object| *object == marker);
    let (moved, ordered) = marker_index.map_or((chosen, &[][..]), |index| {
        (&chosen[..index], &chosen[index + 1..])
    });
    if moved
        .iter()
        .chain(ordered)
        .any(|object| !top.contains(object))
        || chosen
            .iter()
            .enumerate()
            .any(|(index, object)| chosen[..index].contains(object))
    {
        return None;
    }
    let remaining = top
        .iter()
        .copied()
        .filter(|object| !moved.contains(object) && !ordered.contains(object))
        .collect::<Vec<_>>();
    if marker_index.is_some() {
        return if remaining.len() <= 1 {
            Some(Progress::FinishMoveAny)
        } else {
            Some(Progress::Order(remaining))
        };
    }
    if remaining.is_empty() {
        Some(Progress::FinishMoveAny)
    } else {
        Some(Progress::MoveAny(
            remaining.into_iter().chain([marker]).collect(),
        ))
    }
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let engine = engine.into();
    let choice = choice(engine, stack_object)?;
    candidates_for_choice(engine, &choice, stack_object, chosen)
}

fn candidates_for_choice(
    engine: RulesQuery<'_>,
    choice: &Choice,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    if matches!(choice.mode, ChoiceMode::Reorder { shuffle: true })
        && engine.is_resolving_object(stack_object)
    {
        return (choice.top == chosen).then_some(vec![stack_object]);
    }
    if matches!(choice.mode, ChoiceMode::InspectedPlacement { .. }) {
        return placement::stage(choice, stack_object, chosen).map(|stage| vec![stage.card()]);
    }
    if matches!(choice.mode, ChoiceMode::InspectedHand { .. }) {
        return inspected_hand::current_candidates(engine, choice, stack_object, chosen);
    }
    let progress = if matches!(choice.mode, ChoiceMode::Scry) {
        scry_progress(choice, stack_object, chosen)?
    } else {
        progress(choice, chosen)?
    };
    match progress {
        Progress::MoveOne(candidates)
        | Progress::MoveAny(candidates)
        | Progress::Order(candidates)
        | Progress::ScryBottom(candidates)
        | Progress::ScryTop(candidates) => Some(candidates),
        Progress::InspectShuffle => Some(vec![stack_object]),
        Progress::Shuffle | Progress::Finish | Progress::Complete | Progress::FinishMoveAny => None,
    }
}

/// The inspected cards in their current top-to-bottom order. A library search
/// has no corresponding ordered fact.
pub(super) fn current_inspected_order<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<(PlayerId, PlayerId, Vec<ObjectId>)> {
    current_inspected_library(engine, stack_object)
        .map(|library| (library.controller, library.owner, library.top))
}

pub(super) struct InspectedLibrary {
    pub controller: PlayerId,
    pub owner: PlayerId,
    pub top: Vec<ObjectId>,
    pub explicit_look: bool,
}

pub(super) fn current_inspected_library<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<InspectedLibrary> {
    let engine = engine.into();
    let choice = choice(engine, stack_object)?;
    (!matches!(choice.mode, ChoiceMode::CloakHand)).then_some(InspectedLibrary {
        controller: choice.controller,
        owner: choice.target,
        top: choice.top,
        explicit_look: match choice.mode {
            ChoiceMode::Reorder { shuffle: true } => !engine.is_resolving_object(stack_object),
            ChoiceMode::Reorder { shuffle: false }
            | ChoiceMode::Inspect
            | ChoiceMode::MoveOne { .. }
            | ChoiceMode::Cloak { .. }
            | ChoiceMode::InspectedPlacement { .. } => true,
            ChoiceMode::InspectedHand { selected_moved, .. } => !selected_moved,
            ChoiceMode::Hideaway
            | ChoiceMode::CloakHand
            | ChoiceMode::ManifestFromInspectedLibraryTop
            | ChoiceMode::OrderAfterMove
            | ChoiceMode::Scry
            | ChoiceMode::MoveAny { .. } => false,
        },
    })
}

pub(super) fn decision_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<PlayerId> {
    Some(choice(engine.into(), stack_object)?.controller)
}

pub(super) fn visible_region_objects<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    region: RegionId,
) -> Option<Vec<ObjectId>> {
    let choice = choice(engine.into(), stack_object)?;
    (choice.region == region).then(|| choice.top.into_iter().rev().collect())
}

pub(super) fn choice_prompt(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<&'static str> {
    let choice = choice(engine.rules_query(), stack_object)?;
    if matches!(choice.mode, ChoiceMode::InspectedPlacement { .. }) {
        return placement::stage(&choice, stack_object, chosen).map(placement::Stage::prompt);
    }
    if matches!(choice.mode, ChoiceMode::InspectedHand { .. }) {
        return inspected_hand::prompt(engine.rules_query(), &choice, stack_object, chosen);
    }
    let stage = if matches!(choice.mode, ChoiceMode::Scry) {
        scry_progress(&choice, stack_object, chosen)?
    } else {
        progress(&choice, chosen)?
    };
    match stage {
        Progress::ScryBottom(_) => Some("Choose the next card to put on the bottom"),
        Progress::MoveAny(_) => Some("Choose the next card to put into the graveyard"),
        Progress::Shuffle | Progress::InspectShuffle => Some("Shuffle that library?"),
        Progress::MoveOne(_)
            if matches!(choice.mode, ChoiceMode::ManifestFromInspectedLibraryTop) =>
        {
            Some("Choose a card to manifest")
        }
        Progress::MoveOne(_) => Some("Choose a card from the inspected cards"),
        Progress::Order(_) | Progress::ScryTop(_) => Some("Choose the next card to put on top"),
        Progress::Finish | Progress::Complete | Progress::FinishMoveAny => None,
    }
}

pub(super) fn matches_current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
    mandatory_choice: bool,
) -> bool {
    let query = engine.rules_query();
    let Some(choice) = choice(query, stack_object) else {
        return false;
    };
    (mandatory_choice || allows_decline(query, &choice, stack_object, chosen))
        && candidates_for_choice(query, &choice, stack_object, chosen).as_deref()
            == Some(candidates)
}

fn allows_decline(
    query: RulesQuery<'_>,
    choice: &Choice,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> bool {
    if matches!(choice.mode, ChoiceMode::InspectedHand { .. }) {
        return inspected_hand::allows_decline(query, choice, stack_object, chosen);
    }
    if matches!(choice.mode, ChoiceMode::InspectedPlacement { .. }) {
        return placement::stage(choice, stack_object, chosen).is_some();
    }
    if matches!(choice.mode, ChoiceMode::Scry) {
        return matches!(
            scry_progress(choice, stack_object, chosen),
            Some(Progress::ScryBottom(_))
        );
    }
    matches!(
        progress(choice, chosen),
        Some(Progress::Shuffle | Progress::InspectShuffle)
    )
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &SpellState,
) -> MagicOutcome {
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if choice.controller != spell.controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    match choice.mode {
        ChoiceMode::InspectedHand { .. } => {
            return inspected_hand::begin(engine, meta, stack_object, &choice);
        }
        ChoiceMode::InspectedPlacement { .. } => {
            if placement::stage(&choice, stack_object, &[]).is_none() {
                return placement::finish(engine, meta, stack_object, &choice, None);
            }
            return engine.suspend_spell_resolution_for_object_choice(
                meta,
                stack_object,
                choice.controller,
                choice.top,
            );
        }
        ChoiceMode::Cloak { .. } | ChoiceMode::CloakHand if choice.top.is_empty() => {
            return cloak::finish(engine, meta, stack_object, &choice, &[]);
        }
        ChoiceMode::ManifestFromInspectedLibraryTop if choice.top.is_empty() => {
            return manifest_dread::finish(engine, meta, stack_object, &choice, None);
        }
        ChoiceMode::Scry if choice.top.is_empty() => {
            return scry::finish(engine, meta, stack_object, &choice, &[], &[]);
        }
        ChoiceMode::Reorder { shuffle } if choice.top.len() <= 1 => {
            return finish_order(engine, meta, stack_object, &choice, &choice.top, shuffle);
        }
        // An empty region leaves a move-one spell with nothing to look at,
        // nothing to take and nothing to order, so it resolves without asking.
        ChoiceMode::MoveOne { .. } if choice.top.is_empty() => {
            let mutations = vec![start_resolving(engine, stack_object)];
            return engine.finish_instant(
                meta,
                stack_object,
                InstantResolutionEffects {
                    mutations,
                    ..InstantResolutionEffects::default()
                },
            );
        }
        ChoiceMode::MoveAny { .. } if choice.top.is_empty() => {
            return surveil::finish(engine, meta, stack_object, &choice, &[]);
        }
        _ => {}
    }
    let Some(candidates) = current_candidates(engine.rules_query(), stack_object, &[]) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    engine.suspend_spell_resolution_for_object_choice(
        meta,
        stack_object,
        choice.controller,
        candidates,
    )
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if matches!(
        choice.mode,
        ChoiceMode::Cloak { .. } | ChoiceMode::CloakHand
    ) {
        return cloak::answer(
            engine,
            meta,
            stack_object,
            &choice,
            selected,
            chosen,
            in_flight,
        );
    }
    if matches!(choice.mode, ChoiceMode::ManifestFromInspectedLibraryTop) {
        return manifest_dread::finish(engine, meta, stack_object, &choice, selected);
    }
    if matches!(choice.mode, ChoiceMode::Hideaway) {
        return hideaway::finish(engine, meta, stack_object, &choice, selected);
    }
    if matches!(choice.mode, ChoiceMode::Scry) {
        return scry::finish_suspended(
            engine,
            meta,
            stack_object,
            selected,
            chosen,
            in_flight,
            &choice,
        );
    }
    if matches!(choice.mode, ChoiceMode::InspectedHand { .. }) {
        return inspected_hand::answer(
            engine,
            meta,
            stack_object,
            &choice,
            selected,
            chosen,
            in_flight,
        );
    }
    if matches!(choice.mode, ChoiceMode::InspectedPlacement { .. }) {
        return placement::answer(engine, meta, stack_object, &choice, selected, in_flight);
    }
    let Some(step) = progress(&choice, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    match step {
        Progress::MoveAny(candidates) => {
            let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let mut chosen = chosen.to_vec();
            chosen.push(selected);
            if matches!(progress(&choice, &chosen), Some(Progress::FinishMoveAny)) {
                return surveil::finish(engine, meta, stack_object, &choice, &chosen);
            }
            let Some(candidates) = current_candidates(engine.rules_query(), stack_object, &chosen)
            else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            continue_choice(
                engine,
                stack_object,
                choice.controller,
                candidates,
                chosen,
                in_flight,
            )
        }
        Progress::MoveOne(candidates) => {
            let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            if !chosen.is_empty() {
                return faulted(EngineFault::InvalidInFlightCursor);
            }
            let mut chosen = vec![selected];
            let remaining = choice
                .top
                .iter()
                .copied()
                .filter(|object| *object != selected)
                .collect::<Vec<_>>();
            if remaining.len() <= 1 {
                chosen.extend(remaining);
                return finish_move_one(engine, meta, stack_object, &choice, &chosen);
            }
            move_one::pause(
                engine,
                in_flight.meta,
                stack_object,
                &choice,
                selected,
                remaining,
            )
        }
        Progress::Order(candidates) => {
            let Some(selected) = selected.filter(|object| candidates.contains(object)) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            let mut chosen = chosen.to_vec();
            chosen.push(selected);
            let remaining = choice
                .top
                .iter()
                .copied()
                .filter(|object| !chosen.contains(object))
                .collect::<Vec<_>>();
            if remaining.len() == 1 {
                chosen.push(remaining[0]);
            }
            if matches!(choice.mode, ChoiceMode::MoveAny { .. })
                && matches!(progress(&choice, &chosen), Some(Progress::FinishMoveAny))
            {
                return surveil::finish(engine, meta, stack_object, &choice, &chosen);
            }
            if matches!(choice.mode, ChoiceMode::OrderAfterMove) && remaining.len() <= 1 {
                return finish_with_bottom(engine, meta, stack_object, &choice, &chosen, 0);
            }
            if let ChoiceMode::Reorder { shuffle } = choice.mode
                && chosen.len() == choice.top.len()
            {
                let meta = if shuffle { in_flight.meta } else { meta };
                return finish_order(engine, meta, stack_object, &choice, &chosen, shuffle);
            }
            let Some(candidates) = current_candidates(engine.rules_query(), stack_object, &chosen)
            else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            continue_choice(
                engine,
                stack_object,
                choice.controller,
                candidates,
                chosen,
                in_flight,
            )
        }
        Progress::Shuffle => {
            if selected.is_some_and(|object| object != stack_object)
                || !engine.rules_query().is_resolving_object(stack_object)
                || chosen != choice.top
            {
                return faulted(EngineFault::InvalidInFlightCursor);
            }
            finish_reorder_tail(
                engine,
                meta,
                stack_object,
                &choice,
                Vec::new(),
                selected.is_some(),
            )
        }
        Progress::InspectShuffle => {
            if selected.is_some_and(|object| object != stack_object) || !chosen.is_empty() {
                return faulted(EngineFault::InvalidInFlightCursor);
            }
            finish_inspection(engine, meta, stack_object, &choice, selected.is_some())
        }
        Progress::Finish => finish_with_bottom(engine, meta, stack_object, &choice, &choice.top, 0),
        Progress::FinishMoveAny => surveil::finish(engine, meta, stack_object, &choice, chosen),
        Progress::Complete => faulted(EngineFault::InvalidInFlightCursor),
        Progress::ScryBottom(_) | Progress::ScryTop(_) => unreachable!("handled above"),
    }
}

fn continue_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    candidates: Vec<ObjectId>,
    chosen: Vec<ObjectId>,
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    let result = match in_flight.subject {
        super::in_flight::InFlightSubject::ResolutionSpell(_) => in_flight
            .continue_spell_resolution_object_choice(
                stack_object,
                controller,
                candidates.clone(),
                chosen,
            ),
        super::in_flight::InFlightSubject::ResolutionAbility(_) => in_flight
            .continue_ability_object_choice(stack_object, controller, candidates.clone(), chosen),
        _ => Err(EngineFault::InvalidInFlightCursor),
    };
    if let Err(error) = result {
        return faulted(error);
    }
    let authority = match in_flight.subject {
        super::in_flight::InFlightSubject::ResolutionSpell(_) => {
            super::controlled_play::resolving_spell_authority(
                engine.rules_query(),
                controller,
                stack_object,
            )
        }
        super::in_flight::InFlightSubject::ResolutionAbility(_) => {
            engine.decision_authority(controller)
        }
        _ => None,
    }
    .or_else(|| engine.decision_authority(controller))
    .expect("validated library-reorder decision player");
    MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
        id: in_flight.decision,
        player: controller,
        authority,
        source: stack_object,
        expected_revision: in_flight.decision_revision,
        candidates,
    })
}

fn finish_order(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    order: &[ObjectId],
    shuffle: bool,
) -> MagicOutcome {
    if shuffle {
        return optional_shuffle::pause(engine, meta, stack_object, choice, order);
    }
    finish_with_bottom(engine, meta, stack_object, choice, order, 0)
}

fn record_inspection(
    query: RulesQuery<'_>,
    stack_object: ObjectId,
    choice: &Choice,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if let Some(mut knowledge) = super::knowledge::objects_mutation(
        query,
        &RulesSource::Object(ObjectReference::Live(stack_object)),
        choice.controller,
        &choice.top,
    )? {
        super::knowledge::record_observation(
            &mut knowledge,
            choice.controller,
            crate::state::CardObservation::Looked,
        );
        mutations.push(knowledge);
    }
    Ok(())
}

fn reorder_event(
    query: RulesQuery<'_>,
    choice: &Choice,
    order: &[ObjectId],
    bottom_count: usize,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if order.len() != choice.top.len()
        || bottom_count > order.len()
        || order.iter().any(|object| !choice.top.contains(object))
        || order
            .iter()
            .enumerate()
            .any(|(index, object)| order[..index].contains(object))
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    let region = query
        .active_game()
        .regions
        .get(choice.region)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let before = &region.loose_objects;
    if before
        .iter()
        .rev()
        .take(choice.top.len())
        .copied()
        .collect::<Vec<_>>()
        != choice.top
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if choice.top.is_empty() {
        return Ok(None);
    }
    let mut after = order[..bottom_count].to_vec();
    after.extend(&before[..before.len() - choice.top.len()]);
    after.extend(order[bottom_count..].iter().rev().copied());
    let after_identity_epoch = region
        .identity_epoch
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(Some(MagicEventKind::RegionReordered(RegionReorderEvent {
        game: query.address().game,
        region: choice.region,
        before: before.to_vec(),
        after,
        affected: choice.top.clone(),
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch,
    })))
}

fn finish_with_bottom(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    order: &[ObjectId],
    bottom_count: usize,
) -> MagicOutcome {
    let query = engine.rules_query();
    let mut mutations = if matches!(
        query.object(stack_object).map(|object| &object.role),
        Some(crate::state::ObjectRole::Spell(_))
    ) {
        super::resolve::resolving_mutations(engine, stack_object)
    } else {
        Vec::new()
    };
    match reorder_event(query, choice, order, bottom_count) {
        Ok(event) => mutations.extend(event),
        Err(error) => return faulted(error),
    }
    if matches!(choice.mode, ChoiceMode::Reorder { .. }) {
        if let Err(error) = record_inspection(query, stack_object, choice, &mut mutations) {
            return faulted(error);
        }
    } else {
        match super::knowledge::objects_mutation(
            query,
            &RulesSource::Object(ObjectReference::Live(stack_object)),
            choice.controller,
            order,
        ) {
            Ok(event) => mutations.extend(event),
            Err(error) => return faulted(error),
        }
    }
    // Scry 0 is no scry event (CR 701.22b). An empty library is one.
    if matches!(choice.mode, ChoiceMode::Scry)
        && choice.count > 0
        && choice.target == choice.controller
    {
        mutations.push(MagicEventKind::KeywordActionPerformed {
            game: query.address().game,
            player: choice.controller,
            action: PerformedKeywordAction::Scry,
            amount: u64::try_from(choice.top.len()).unwrap_or(u64::MAX),
            object: None,
            other: None,
        });
        if bottom_count > 0 {
            mutations.push(MagicEventKind::KeywordActionPerformed {
                game: query.address().game,
                player: choice.controller,
                action: PerformedKeywordAction::BottomWhileScry,
                amount: u64::try_from(bottom_count).unwrap_or(u64::MAX),
                object: None,
                other: None,
            });
        }
    }
    finish_reorder_tail(engine, meta, stack_object, choice, mutations, false)
}

fn finish_reorder_tail(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    mut mutations: Vec<MagicEventKind>,
    shuffle: bool,
) -> MagicOutcome {
    if let Some(schedule) = choice.schedule.as_ref() {
        let (source, controller, provenance_program) = match engine
            .state
            .objects()
            .get(stack_object)
            .map(|object| &object.role)
        {
            Some(crate::state::ObjectRole::Spell(spell)) => (
                ObjectReference::Live(stack_object),
                spell.controller,
                spell.program,
            ),
            Some(crate::state::ObjectRole::StackAbility(ability)) => {
                (ability.source.clone(), ability.controller, ability.program)
            }
            _ => return faulted(EngineFault::StackObject),
        };
        let Some(effect_id) = engine
            .state
            .effects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .ok()
            .and_then(|mut ids| ids.pop())
        else {
            return faulted(EngineFault::EffectIdentity);
        };
        let event = match super::schedule::program_event(
            engine.rules_query(),
            effect_id,
            super::schedule::ScheduledProgramContext {
                source,
                controller,
                provenance_program,
            },
            schedule.ability,
            schedule.boundary,
            schedule.captures.as_slice(),
        ) {
            Ok(event) => event,
            Err(error) => return faulted(error),
        };
        mutations.push(event);
    }
    let library_edits = shuffle
        .then(|| crate::state::LibraryEdit::shuffle(choice.target))
        .into_iter()
        .collect();
    match engine
        .rules_query()
        .object(stack_object)
        .map(|object| &object.role)
    {
        Some(crate::state::ObjectRole::Spell(_)) => engine.finish_instant(
            meta,
            stack_object,
            InstantResolutionEffects {
                mutations,
                library_edits,
                ..InstantResolutionEffects::default()
            },
        ),
        Some(crate::state::ObjectRole::StackAbility(_)) => engine.finish_stack_ability_reorder(
            meta,
            stack_object,
            mutations,
            library_edits,
            Vec::new(),
            Vec::new(),
        ),
        _ => faulted(EngineFault::StackObject),
    }
}

fn finish_inspection(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    shuffle: bool,
) -> MagicOutcome {
    let query = engine.rules_query();
    let Some(region) = query.active_game().regions.get(choice.region) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let current_top = region
        .loose_objects
        .iter()
        .rev()
        .take(choice.top.len())
        .copied()
        .collect::<Vec<_>>();
    if current_top != choice.top {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut mutations = if matches!(
        query.object(stack_object).map(|object| &object.role),
        Some(crate::state::ObjectRole::Spell(_))
    ) {
        vec![start_resolving(engine, stack_object)]
    } else {
        Vec::new()
    };
    if let Err(error) = record_inspection(query, stack_object, choice, &mut mutations) {
        return faulted(error);
    }
    let library_edits = shuffle
        .then(|| crate::state::LibraryEdit::shuffle(choice.target))
        .into_iter()
        .collect();
    match query.object(stack_object).map(|object| &object.role) {
        Some(crate::state::ObjectRole::Spell(_)) => engine.finish_instant(
            meta,
            stack_object,
            InstantResolutionEffects {
                mutations,
                library_edits,
                ..InstantResolutionEffects::default()
            },
        ),
        Some(crate::state::ObjectRole::StackAbility(_)) => engine.finish_stack_ability_reorder(
            meta,
            stack_object,
            mutations,
            library_edits,
            Vec::new(),
            Vec::new(),
        ),
        _ => faulted(EngineFault::StackObject),
    }
}

pub(super) fn resolve_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> MagicOutcome {
    let Some(choice) = choice_from_effects(engine.rules_query(), effects, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if choice.controller != ability.controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if matches!(
        choice.mode,
        ChoiceMode::Cloak { .. } | ChoiceMode::CloakHand
    ) && choice.top.is_empty()
    {
        return cloak::finish(engine, meta, stack_object, &choice, &[]);
    }
    if matches!(choice.mode, ChoiceMode::ManifestFromInspectedLibraryTop) && choice.top.is_empty() {
        return manifest_dread::finish(engine, meta, stack_object, &choice, None);
    }
    if matches!(choice.mode, ChoiceMode::InspectedHand { .. }) {
        return inspected_hand::begin(engine, meta, stack_object, &choice);
    }
    if matches!(choice.mode, ChoiceMode::InspectedPlacement { .. }) {
        if placement::stage(&choice, stack_object, &[]).is_none() {
            return placement::finish(engine, meta, stack_object, &choice, None);
        }
        return engine.suspend_resolution_for_object_choice(
            meta,
            stack_object,
            choice.controller,
            choice.top,
        );
    }
    if matches!(choice.mode, ChoiceMode::Hideaway) && choice.top.is_empty() {
        return hideaway::finish(engine, meta, stack_object, &choice, None);
    }
    if let ChoiceMode::Reorder { shuffle } = choice.mode
        && choice.top.len() <= 1
    {
        return finish_order(engine, meta, stack_object, &choice, &choice.top, shuffle);
    }
    if matches!(choice.mode, ChoiceMode::Scry) && choice.top.is_empty() {
        return scry::finish(engine, meta, stack_object, &choice, &[], &[]);
    }
    if matches!(choice.mode, ChoiceMode::MoveAny { .. }) && choice.top.is_empty() {
        return surveil::finish(engine, meta, stack_object, &choice, &[]);
    }
    let Some(candidates) = current_candidates(engine.rules_query(), stack_object, &[]) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    engine.suspend_resolution_for_object_choice(meta, stack_object, choice.controller, candidates)
}

fn finish_move_one(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let ChoiceMode::MoveOne { destination } = choice.mode else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some((&moved, order)) = chosen.split_first() else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if chosen.len() != choice.top.len()
        || chosen.iter().any(|object| !choice.top.contains(object))
        || chosen
            .iter()
            .enumerate()
            .any(|(index, object)| chosen[..index].contains(object))
    {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let query = engine.rules_query();
    let Some(region) = query.active_game().regions.get(choice.region) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let before = region.loose_objects.clone();
    if before
        .iter()
        .rev()
        .take(choice.top.len())
        .copied()
        .collect::<Vec<_>>()
        != choice.top
    {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Ok(Some(request)) = super::zone_move::plan(
        query,
        &TargetRef::Object(moved),
        destination,
        choice.controller,
    ) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let mut after = before[..before.len() - choice.top.len()].to_vec();
    after.push(moved);
    after.extend(order.iter().rev().copied());
    let Some(after_identity_epoch) = region.identity_epoch.checked_add(1) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let mut mutations = vec![start_resolving(engine, stack_object)];
    mutations.push(MagicEventKind::RegionReordered(RegionReorderEvent {
        game: query.address().game,
        region: choice.region,
        before: before.to_vec(),
        after,
        affected: choice.top.clone(),
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch,
    }));
    if let Err(error) = record_inspection(query, stack_object, choice, &mut mutations) {
        return faulted(error);
    }
    engine.finish_instant(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations,
            before_zone_change_batches: vec![vec![request]],
            ..InstantResolutionEffects::default()
        },
    )
}
