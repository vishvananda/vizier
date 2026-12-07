use vizier_content_magic::{AbilityDefId, PermanentType};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::in_flight::InFlightAction;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{
    CopiableValues, CopyState, ObjectReference, ObjectRole, ZoneKind, derive_copiable_values,
};

struct CopyEntryChoice {
    ability: AbilityDefId,
    permanent_type: PermanentType,
    add_card_type: Option<PermanentType>,
    copy_colors: bool,
    retained_ability: Option<AbilityDefId>,
}

struct CopyProgress {
    controller: PlayerId,
    copy: Option<CopyState>,
    next: Option<Vec<ObjectId>>,
}

fn abilities(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<std::borrow::Cow<'_, [AbilityDefId]>> {
    crate::state::characteristics::copiable_ability_ids(
        engine.state.objects().get(object)?,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .ok()
}

pub(super) fn applies(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    abilities(engine, stack_object).is_some_and(|abilities| {
        abilities
            .iter()
            .any(|&ability| engine.pack.copy_entry(ability).is_some())
    })
}

fn options(
    engine: &MagicEngine,
    ids: &[AbilityDefId],
    used: &[AbilityDefId],
) -> Option<(CopyEntryChoice, Vec<ObjectId>)> {
    ids.iter()
        .filter(|ability| !used.contains(ability))
        .find_map(|&ability| {
            let (permanent_type, add_card_type, copy_colors, retained_ability) =
                engine.pack.copy_entry(ability)?;
            let choice = CopyEntryChoice {
                ability,
                permanent_type,
                add_card_type,
                copy_colors,
                retained_ability,
            };
            let candidates = candidates(engine, &choice)?;
            (!candidates.is_empty()).then_some((choice, candidates))
        })
}

fn candidates(engine: &MagicEngine, choice: &CopyEntryChoice) -> Option<Vec<ObjectId>> {
    let card_type = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(choice.permanent_type.oracle_name())?;
    let mut result = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.state.objects().get(*object).is_some_and(|state| {
                matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })
        })
        .filter(|object| {
            engine
                .current_characteristics(*object)
                .is_ok_and(|values| values.type_line.card_types.contains(&card_type))
        })
        .collect::<Vec<_>>();
    result.sort_unstable();
    Some(result)
}

fn values(engine: &MagicEngine, object: ObjectId) -> Option<CopiableValues> {
    derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .ok()
}

fn replacement_values(
    engine: &MagicEngine,
    choice: &CopyEntryChoice,
    prospective: &CopiableValues,
    source: ObjectId,
) -> Option<CopiableValues> {
    let mut copied = values(engine, source)?;
    if let Some(add_card_type) = choice.add_card_type {
        let card_type = engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(add_card_type.oracle_name())?;
        copied.type_line.card_types.push(card_type);
        copied
            .type_line
            .card_types
            .sort_by_key(|card_type| card_type.index());
        copied.type_line.card_types.dedup();
    }
    if !choice.copy_colors {
        copied.colors = prospective.colors;
    }
    if let Some(retained_ability) = choice.retained_ability {
        // The added ability may already be present as a separate occurrence.
        copied.abilities.push(retained_ability);
        copied.abilities.sort_by_key(|ability| ability.index());
    }
    Some(copied)
}

pub(super) enum ProspectiveCopy {
    Pending(Vec<ObjectId>),
    Ready(Option<CopyState>),
}

/// Derive the next replacement before creating the token. Each accepted or
/// declined effect is used once, including effects acquired from a chosen copy.
pub(super) fn prepare_created(
    engine: &MagicEngine,
    original: &CopyState,
    answers: &[Option<ObjectId>],
) -> Result<ProspectiveCopy, EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    if answers.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid);
    }
    let mut used = Vec::with_capacity(answers.len());
    let mut replacement = None::<CopyState>;
    for &answer in answers {
        let prospective = replacement.as_ref().unwrap_or(original);
        let (choice, candidates) =
            options(engine, &prospective.copiable.abilities, &used).ok_or(invalid)?;
        if let Some(source) = answer {
            if candidates.binary_search(&source).is_err() {
                return Err(invalid);
            }
            let copiable = replacement_values(engine, &choice, &prospective.copiable, source)
                .ok_or(EngineFault::Characteristics)?;
            replacement = Some(CopyState {
                established_at: original.established_at,
                copiable,
                copied_from: ObjectReference::Live(source),
            });
        }
        used.push(choice.ability);
    }
    let prospective = replacement.as_ref().unwrap_or(original);
    Ok(
        match options(engine, &prospective.copiable.abilities, &used) {
            Some((_, candidates)) => ProspectiveCopy::Pending(candidates),
            None => ProspectiveCopy::Ready(replacement),
        },
    )
}

/// Replay each announced copy using the characteristics the permanent would
/// have at that point. A newly acquired replacement can apply at the same
/// entry event, but an effect that already applied cannot repeat (CR 614.5).
fn prepare(
    engine: &MagicEngine,
    stack_object: ObjectId,
    history: &[ObjectId],
) -> Option<CopyProgress> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    if !applies(engine, stack_object)
        || history.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let mut prospective = values(engine, stack_object)?;
    let mut used = Vec::with_capacity(history.len());
    for &source in history {
        let (choice, candidates) = options(engine, &prospective.abilities, &used)?;
        if !candidates.contains(&source) {
            return None;
        }
        let copied = replacement_values(engine, &choice, &prospective, source)?;
        used.push(choice.ability);
        prospective = copied;
    }
    let next = options(engine, &prospective.abilities, &used).map(|(_, candidates)| candidates);
    Some(CopyProgress {
        controller: spell.controller,
        copy: history.last().map(|&source| CopyState {
            established_at: engine.state.next_timestamp,
            copiable: prospective,
            copied_from: ObjectReference::Live(source),
        }),
        next,
    })
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    prepare(engine, stack_object, chosen)?.next
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let Some(progress) = prepare(engine, stack_object, &[]) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if controller != progress.controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if let Some(candidates) = progress.next {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            stack_object,
            controller,
            candidates,
        )
    } else {
        finish(engine, meta, stack_object, progress, Vec::new())
    }
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
    history: &[ObjectId],
    continued: &mut InFlightAction,
) -> MagicOutcome {
    let mut history = history.to_vec();
    history.extend(selected);
    let Some(progress) = prepare(engine, stack_object, &history) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let controller = progress.controller;
    if selected.is_some()
        && let Some(candidates) = progress.next
    {
        if let Err(error) = continued.continue_spell_resolution_object_choice(
            stack_object,
            controller,
            candidates.clone(),
            history,
        ) {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
            id: continued.decision,
            player: controller,
            authority: engine
                .decision_authority(controller)
                .expect("validated controller"),
            source: stack_object,
            expected_revision: continued.decision_revision,
            candidates,
        });
    }
    finish(engine, meta, stack_object, progress, history)
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    progress: CopyProgress,
    mut history: Vec<ObjectId>,
) -> MagicOutcome {
    if history.is_empty() {
        return engine.finish_permanent_spell(meta, stack_object, progress.controller, Vec::new());
    }
    if history.len() == 1 {
        history.clear();
    }
    super::entry_values::start(
        engine,
        meta,
        stack_object,
        progress.controller,
        progress.copy,
        Vec::new(),
        history,
    )
}

pub(super) fn prepared_copy(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    history: &[ObjectId],
) -> Option<CopyState> {
    let progress = prepare(engine, stack_object, history)?;
    progress.copy.filter(|_| progress.controller == controller)
}
