//! Bind a resolution selection to its object-set program parameter.
use super::in_flight::{InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{ObjectReference, SpellState, StackAbilityState, ZoneKind};
use vizier_content_magic::{
    AbilityDefinition, AbilityZone, ResolutionObjectChoiceDefinition, TargetPredicate,
    TriggerPlayer,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::Program;

#[path = "resolution_bound_library_order.rs"]
mod library_order;
pub(super) use library_order::begin_pending as begin_pending_order;
pub(in crate::game) use library_order::pending_order as pending_library_order;
#[path = "resolution_object_set_subject.rs"]
mod subject;
use subject::Subject;

pub(super) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (subject, definition) = Subject::load(engine, object)?;
    let program = engine.pack.catalog().program(subject.program())?;
    let (choice, library) = selection(&definition, program)?;
    let controller = subject.controller();
    if library
        && choice.maximum > 1
        && !subject.choices().ordered_objects.is_empty()
        && vizier_content_magic::bound_library_choice::requests_order(program)
    {
        return library_order::choice(engine, object, subject, choice);
    }
    let candidates = if library {
        let query = engine.rules_query();
        let mut candidates = super::resolution_object_choice::eligible_candidates(
            query,
            controller,
            &subject.source(object),
            choice,
        )?;
        super::library_search_act::restrict(query, controller, &mut candidates);
        super::library_search::sort_inspected_candidates(query, &mut candidates);
        candidates
    } else {
        let mut hand = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(controller)))
            .to_vec();
        hand.sort_unstable();
        hand
    };
    let available = u32::try_from(candidates.len()).ok()?;
    if !library && available > u32::from(choice.maximum) {
        return None;
    }
    Some((
        controller,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            // A search that finds nothing asks for nothing.
            minimum: available.min(u32::from(choice.minimum)),
            maximum: available.min(u32::from(choice.maximum)),
            ordered: false,
            candidates,
        },
    ))
}

fn selection<'a>(
    definition: &'a AbilityDefinition,
    program: &Program,
) -> Option<(&'a ResolutionObjectChoiceDefinition, bool)> {
    let choice = definition.resolution_object_choice.as_deref()?;
    if choice.minimum != 0
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
    {
        return None;
    }
    if vizier_content_magic::bound_library_choice::choice(definition, program).is_some() {
        return Some((choice, true));
    }
    vizier_content_magic::chroma_reveal::decode(program)?;
    if choice.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !choice.reveal
        || choice.predicate
            != (TargetPredicate::ZoneCards {
                zone: AbilityZone::Hand,
                card_types: vec![],
                required_supertypes: vec![],
                required_subtypes: vec![],
            })
    {
        return None;
    }
    Some((choice, false))
}

pub(in crate::game) fn selects_from_library(engine: &MagicEngine, object: ObjectId) -> bool {
    Subject::load(engine, object).is_some_and(|(subject, definition)| {
        engine
            .pack
            .catalog()
            .program(subject.program())
            .and_then(|program| {
                vizier_content_magic::bound_library_choice::choice(&definition, program)
            })
            .is_some()
    })
}

pub(in crate::game) fn current_library_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    if !selects_from_library(engine, object) {
        return None;
    }
    current_choice(engine, object).map(|(player, spec)| (player, spec.candidates))
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| is_selection_subject(engine, cursor.subject))
}

pub(super) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
    definition: &AbilityDefinition,
) -> Option<MagicOutcome> {
    begin(engine, meta, object, Subject::Spell(spell), definition)
}

pub(super) fn begin_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Option<MagicOutcome> {
    vizier_content_magic::bound_library_choice::choice(
        definition,
        engine.pack.catalog().program(ability.program)?,
    )?;
    begin(engine, meta, object, Subject::Ability(ability), definition)
}

fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    subject: Subject<'_>,
    definition: &AbilityDefinition,
) -> Option<MagicOutcome> {
    let (_, library) = selection(
        definition,
        engine.pack.catalog().program(subject.program())?,
    )?;
    let Some((player, spec)) = current_choice(engine, object) else {
        return Some(super::command::faulted(EngineFault::InvalidInFlightChoices));
    };
    let selected = engine.in_flight.as_ref().and_then(|cursor| {
        cursor
            .object_group_selections
            .iter()
            .find(|answer| answer.choice.same_selection_domain(&spec))
            .map(|answer| answer.objects.clone())
    });
    let selected = match selected {
        Some(selected) => selected,
        None if spec.candidates.is_empty() => vec![],
        None => {
            return Some(super::in_flight::suspend_object_group_choice(
                engine,
                meta,
                player,
                subject.cursor_subject(object),
                spec,
            ));
        }
    };
    Some(finish(
        engine, meta, object, subject, definition, &spec, library, selected,
    ))
}

/// Finish a library selection of `view` on `copy` with the cards that its
/// player found before a recorded question interrupted the entry.
pub(in crate::game) fn replay_library(
    view: &MagicEngine,
    copy: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    found: &[ObjectId],
) -> Option<MagicOutcome> {
    if !selects_from_library(view, object) {
        return None;
    }
    let (subject, definition) = Subject::load(view, object)?;
    let (_, spec) = current_choice(view, object)?;
    Some(finish(
        copy,
        meta,
        object,
        subject,
        &definition,
        &spec,
        true,
        found.to_vec(),
    ))
}

#[expect(
    clippy::too_many_arguments,
    reason = "one suspended choice carries its subject, programs and candidates"
)]
fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    subject: Subject<'_>,
    definition: &AbilityDefinition,
    spec: &ObjectGroupChoiceSpec,
    library: bool,
    selected: Vec<ObjectId>,
) -> MagicOutcome {
    let valid = vizier_engine::target::validate_selection(
        &selected,
        vizier_engine::target::SelectionLimits {
            minimum: spec.minimum,
            maximum: spec.maximum,
            allow_repeated: false,
        },
        |id| Ok::<_, EngineFault>(spec.candidates.contains(id)),
    );
    if valid != Ok(true) {
        return super::command::faulted(EngineFault::InvalidInFlightChoices);
    }
    // The chooser has searched their own library, also when no card is found
    // (rule 701.23b). The order of the found cards is no second search.
    let searched = (library && subject.choices().ordered_objects.is_empty())
        .then(|| super::library_search_act::performed(engine.rules_query(), subject.controller()))
        .flatten();
    let multiple = selected.len() > 1;
    let mut choices = subject.choices().clone();
    choices.ordered_objects = selected.into_iter().map(ObjectReference::Live).collect();
    let effects = match subject.evaluate(engine, object, definition, &choices) {
        Ok(effects) => effects,
        Err(error) => return super::command::faulted(error),
    };
    if library && multiple && library_order::ends_with_placement(&effects) {
        library_order::resolve(engine, meta, object, subject, choices, effects, searched)
    } else {
        subject.finish(engine, meta, object, choices, effects, searched)
    }
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    super::in_flight::resume_resolution_object_group(engine, meta, command, current_choice)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &super::in_flight::InFlightAction,
    offered: &ObjectGroupChoiceSpec,
) -> Option<Result<(), EngineFault>> {
    let (InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)) =
        cursor.subject
    else {
        return None;
    };
    let (subject, _) = Subject::load(engine, object)?;
    let (player, expected) = current_choice(engine, object)?;
    Some(
        if cursor.subject == subject.cursor_subject(object)
            && player == cursor.decision_player
            && expected.same_selection_domain(offered)
        {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        },
    )
}

pub(super) fn is_selection_subject(engine: &MagicEngine, cursor_subject: InFlightSubject) -> bool {
    let (InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)) =
        cursor_subject
    else {
        return false;
    };
    Subject::load(engine, object).is_some_and(|(subject, _)| {
        cursor_subject == subject.cursor_subject(object) && current_choice(engine, object).is_some()
    })
}
