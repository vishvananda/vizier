use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::faulted;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingModeDecision};
use crate::state::{
    CopiableValues, CopyState, ModeId, ObjectReference, ObjectRole, derive_copiable_values,
};

pub(super) fn choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, vizier_content_magic::EntryCharacteristicsChoice)> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    let definition = engine.card_definition(stack_object)?;
    Some((
        spell.controller,
        engine.pack.entry_characteristics(definition)?,
    ))
}

/// Put one profile over the copiable values of the entrant.
fn apply(
    engine: &MagicEngine,
    copiable: &mut CopiableValues,
    option: &vizier_content_magic::EntryCharacteristicsOption,
) -> Option<()> {
    copiable.power = Some(CheckedI64::new(option.power));
    copiable.toughness = Some(CheckedI64::new(option.toughness));
    if let Some(subtype) = &option.add_subtype {
        let subtype = engine.pack.catalog().registries.subtypes.id_for(subtype)?;
        copiable.type_line.subtypes.push(subtype);
        copiable.type_line.subtypes.sort_unstable();
        copiable.type_line.subtypes.dedup();
    }
    for keyword in &option.keywords {
        let keyword = engine
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name())?;
        copiable.keywords.push(keyword);
    }
    copiable.keywords.sort_unstable();
    copiable.keywords.dedup();
    Some(())
}

/// A copy of a permanent with a profile choice makes its own choice over the
/// copied values as it enters (rules 614.12a and 707.5). `ordinal` is the
/// answer, counted from one.
pub(super) fn take_profile(engine: &MagicEngine, copy: &mut CopyState, ordinal: i64) -> Option<()> {
    let choice = engine.pack.profile_choice(&copy.copiable.abilities)?;
    let index = usize::try_from(ordinal.checked_sub(1)?).ok()?;
    apply(engine, &mut copy.copiable, choice.options.get(index)?)
}

/// [`take_profile`] for an entrant that a resolving effect moves or creates.
/// One that is no copy takes its profile over its own values.
pub(super) fn take_entry_profile(
    engine: &MagicEngine,
    entrant: ObjectId,
    copy: &mut Option<Box<CopyState>>,
    ordinal: i64,
) -> Option<()> {
    if copy.is_none() {
        let copiable = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            entrant,
        )
        .ok()?;
        *copy = Some(Box::new(CopyState {
            copiable,
            copied_from: ObjectReference::Live(entrant),
            creator: super::object_provenance::creator_of_copy(
                engine,
                &ObjectReference::Live(entrant),
            ),
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        }));
    }
    take_profile(engine, copy.as_mut()?, ordinal)
}

/// Whether `copied` is `values`, or `values` with one of its profiles.
pub(super) fn holds_values(
    engine: &MagicEngine,
    values: &CopiableValues,
    copied: &CopiableValues,
) -> bool {
    values == copied
        || engine
            .pack
            .profile_choice(&values.abilities)
            .is_some_and(|choice| {
                choice.options.iter().any(|option| {
                    let mut profiled = values.clone();
                    apply(engine, &mut profiled, option).is_some() && profiled == *copied
                })
            })
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let Some((decision_player, choice)) = choice(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if decision_player != controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let modes = (1..=choice.options.len())
        .map(|ordinal| ModeId(u32::try_from(ordinal).expect("bounded entry choice")))
        .collect::<Vec<_>>();
    let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_modes(
        &engine.state,
        meta,
        stack_object,
        controller,
        modes.clone(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let pending = PendingModeDecision {
        allow_repetition: false,
        budget: None,
        id: in_flight.decision,
        player: controller,
        authority: engine
            .decision_authority(controller)
            .expect("validated decision subject"),
        spell: stack_object,
        expected_revision: in_flight.decision_revision,
        minimum: 1,
        maximum: 1,
        modes,
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedModes(pending)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: ModeId,
) -> MagicOutcome {
    let Some((controller, copy)) = prepared_copy(engine, stack_object, selected) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    engine.finish_permanent_spell_with_copy(meta, stack_object, controller, Vec::new(), Some(copy))
}

pub(super) fn prepared_copy(
    engine: &MagicEngine,
    stack_object: ObjectId,
    selected: ModeId,
) -> Option<(PlayerId, CopyState)> {
    let (controller, choice) = choice(engine, stack_object)?;
    let option = selected
        .0
        .checked_sub(1)
        .and_then(|index| usize::try_from(index).ok())
        .and_then(|index| choice.options.get(index))?;
    let Ok(mut copiable) = derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        stack_object,
    ) else {
        return None;
    };
    apply(engine, &mut copiable, option)?;
    Some((
        controller,
        CopyState {
            copiable,
            copied_from: ObjectReference::Live(stack_object),
            creator: super::object_provenance::creator_of_copy(
                engine,
                &ObjectReference::Live(stack_object),
            ),
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        },
    ))
}
