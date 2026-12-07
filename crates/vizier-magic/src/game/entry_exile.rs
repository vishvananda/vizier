//! Choice-driven replacement for a permanent that exiles creature cards while
//! entering and receives one selected counter for every card exiled.

use std::collections::BTreeMap;

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind, PendingVariable,
};
use crate::state::{CopyState, DesignationState, ObjectRole, Representation, VariableId, ZoneKind};

#[path = "entry_exile_staging.rs"]
mod staging;

fn stored_copy(engine: &MagicEngine, object: ObjectId) -> Option<CopyState> {
    let state = engine.state.objects().get(object)?;
    let Representation::CardLike(card) = &state.representation else {
        return None;
    };
    card.copy.as_deref().cloned()
}

fn abilities(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Option<Vec<vizier_content_magic::AbilityDefId>> {
    let definition = engine.card_definition(object)?;
    Some(copy.map_or_else(
        || {
            engine
                .pack
                .abilities(definition)
                .iter()
                .map(|ability| ability.id)
                .collect()
        },
        |copy| copy.copiable.abilities.to_vec(),
    ))
}

fn counter_options(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> Option<Vec<vizier_content_magic::CounterKind>> {
    engine
        .pack
        .entry_exile_creature_cards(&abilities(engine, object, copy)?)
}

pub(super) fn is_applicable(
    engine: &MagicEngine,
    object: ObjectId,
    copy: Option<&CopyState>,
) -> bool {
    counter_options(engine, object, copy).is_some()
}

fn chosen_count(engine: &MagicEngine, object: ObjectId) -> Result<u32, EngineFault> {
    let Some(state) = engine.state.objects().get(object) else {
        return Err(EngineFault::SpellDefinition);
    };
    let ObjectRole::Spell(spell) = &state.role else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let value = spell
        .cost
        .chosen_variables
        .get(&VariableId(0))
        .copied()
        .unwrap_or(CheckedI64::ZERO);
    u32::try_from(value.get()).map_err(|_| EngineFault::ProgramEvaluation)
}

fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(EngineFault::ProgramEvaluation)?;
    let candidates = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(controller)))
        .iter()
        .copied()
        .filter(|candidate| {
            engine
                .current_characteristics(*candidate)
                .is_ok_and(|current| current.type_line.card_types.contains(&creature))
        })
        .collect();
    let count = chosen_count(engine, object)?;
    Ok(ObjectGroupChoiceSpec {
        source: Some(object),
        kind: ObjectGroupChoiceKind::CostPayment,
        minimum: count,
        maximum: count,
        ordered: false,
        candidates,
    })
}

pub(super) fn start(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    designations: Vec<DesignationState>,
    copy: Option<CopyState>,
) -> MagicOutcome {
    let Some(options) = counter_options(engine, object, copy.as_ref()) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if options.len() != 3 || engine.in_flight.is_some() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let choice = match choice(engine, object, controller) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    if usize::try_from(choice.minimum).map_or(true, |count| choice.candidates.len() < count) {
        return engine.commit_entry_to_owner_graveyard(meta, object, choice.candidates);
    }
    if choice.minimum == 0 {
        return engine.commit_permanent_entry_with_exile(
            meta,
            object,
            controller,
            designations,
            copy,
            super::permanent_resolution::EntryExileResolution::default(),
        );
    }
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        controller,
        InFlightSubject::ResolutionSpell(object),
        choice,
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("entry exile choice projects"),
    )
}

pub(super) fn is_pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        let InFlightSubject::ResolutionSpell(object) = cursor.subject else {
            return false;
        };
        let copy = stored_copy(engine, object);
        is_applicable(engine, object, copy.as_ref())
            && matches!(
                &cursor.stage,
                InFlightStage::ObjectGroupChoice {
                    kind: ObjectGroupChoiceKind::CostPayment,
                    ..
                } | InFlightStage::Variables { .. }
            )
    })
}

pub(super) fn handles(engine: &MagicEngine, command: &MagicCommand) -> bool {
    is_pending(engine)
        && matches!(
            command,
            MagicCommand::ChooseObjectGroup { .. } | MagicCommand::ChooseVariables { .. }
        )
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let InFlightSubject::ResolutionSpell(object) = cursor.subject else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let copy = stored_copy(engine, object);
    if !is_applicable(engine, object, copy.as_ref()) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let state = engine
        .state
        .objects()
        .get(object)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let ObjectRole::Spell(spell) = &state.role else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if spell.controller != cursor.decision_player {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    match &cursor.stage {
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } => {
            let expected = choice(engine, object, cursor.decision_player)?;
            if *source == expected.source
                && *kind == expected.kind
                && *minimum == expected.minimum
                && *maximum == expected.maximum
                && *ordered == expected.ordered
                && super::object_choice::same_candidate_set(candidates, &expected.candidates)
                && cursor.object_group_selections.is_empty()
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightCursor)
            }
        }
        InFlightStage::Variables { variables, choices } => {
            let expected = usize::try_from(chosen_count(engine, object)?)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let count = staging::count(
                engine.rules_query(),
                cursor.decision_player,
                expected,
                choices,
            )
            .ok_or(EngineFault::InvalidInFlightCursor)?;
            if engine.rules_query().is_resolving_object(object)
                && count != 0
                && cursor.object_group_selections.is_empty()
                && variables == &counter_variables(count)
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightCursor)
            }
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}

fn counter_variables(count: u32) -> Vec<PendingVariable> {
    (0..count)
        .map(|ordinal| PendingVariable {
            allowed_values: Vec::new(),
            id: VariableId(ordinal),
            minimum: CheckedI64::new(1),
            maximum: CheckedI64::new(3),
        })
        .collect()
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let outcome = match command.clone() {
        MagicCommand::ChooseObjectGroup {
            decision_id,
            decision_revision,
            objects,
        } => resume_objects(engine, meta, decision_id, decision_revision, objects),
        MagicCommand::ChooseVariables {
            decision_id,
            decision_revision,
            variables,
        } => resume_counters(engine, meta, decision_id, decision_revision, &variables),
        _ => rejected(CommandRejection::IllegalObjectDecision),
    };
    if !matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        return engine.record_resumed_outcome(key, meta, command, outcome);
    }
    outcome
}

fn matches_resume(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    decision_id: vizier_core::DecisionId,
    decision_revision: vizier_core::StateRevision,
) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.matches_resume_meta(meta)
            && cursor.decision_player == meta.player
            && cursor.decision == decision_id
            && cursor.decision_revision == decision_revision
            && cursor.validate_fence_in(engine).is_ok()
            && validate(engine, cursor).is_ok()
    })
}

fn resume_objects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_id: vizier_core::DecisionId,
    decision_revision: vizier_core::StateRevision,
    objects: Vec<ObjectId>,
) -> MagicOutcome {
    if !matches_resume(engine, meta, decision_id, decision_revision) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let cursor = engine
        .in_flight
        .take()
        .expect("validated entry exile cursor");
    if cursor.clone().select_object_group(objects.clone()).is_err() {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let outcome = staging::start(
        engine,
        meta,
        cursor.subject.object(),
        cursor.decision_player,
        objects,
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}

fn resume_counters(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_id: vizier_core::DecisionId,
    decision_revision: vizier_core::StateRevision,
    variables: &[super::VariableSelection],
) -> MagicOutcome {
    if !matches_resume(engine, meta, decision_id, decision_revision) {
        return rejected(CommandRejection::IllegalVariableDecision);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::IllegalVariableDecision);
    };
    let InFlightStage::Variables {
        variables: expected,
        ..
    } = &cursor.stage
    else {
        return rejected(CommandRejection::IllegalVariableDecision);
    };
    let Some(options) = counter_options(
        engine,
        cursor.subject.object(),
        stored_copy(engine, cursor.subject.object()).as_ref(),
    ) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let supplied = variables
        .iter()
        .map(|selection| (selection.variable, selection.value))
        .collect::<BTreeMap<_, _>>();
    if supplied.len() != variables.len()
        || supplied.len() != expected.len()
        || expected.iter().any(|pending| {
            supplied
                .get(&pending.id)
                .is_none_or(|value| *value < pending.minimum || *value > pending.maximum)
        })
    {
        return rejected(CommandRejection::IllegalVariableDecision);
    }
    let mut counters = BTreeMap::new();
    for pending in expected {
        let Some(value) = supplied.get(&pending.id) else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        let Ok(index) = usize::try_from(value.get() - 1) else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        let Some(counter) = options.get(index).copied() else {
            return rejected(CommandRejection::IllegalVariableDecision);
        };
        let kind = super::source_counter::kind_id(counter);
        let entry = counters.entry(kind).or_insert(CheckedI64::ZERO);
        let Ok(next) = entry.checked_add(CheckedI64::new(1)) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        *entry = next;
    }
    let cursor = engine
        .in_flight
        .take()
        .expect("validated entry exile cursor");
    let object = cursor.subject.object();
    let outcome = engine.commit_permanent_entry_with_exile(
        meta,
        object,
        cursor.decision_player,
        Vec::new(),
        stored_copy(engine, object),
        super::permanent_resolution::EntryExileResolution {
            counters,
            ..Default::default()
        },
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}
