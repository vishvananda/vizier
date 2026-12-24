//! Shared CR 701.39 selection and counter proposal. Bolster never targets.
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::evaluator::{CoreActionEffect, EvaluationError, ProgramEffect};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::EvaluationRegisterFile as RegisterFile;
use crate::state::{ObjectReference, ObjectRole, SpellState, TargetRef, ZoneKind};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [controller, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Bolster));
    };
    let amount = u16::try_from(super::evaluator::int_value(registers, amount.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::Bolster))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Bolster {
        controller: super::evaluator::player_value(registers, controller.index)?,
        amount,
    }));
    Ok(())
}

pub(super) fn candidates(
    engine: &MagicEngine,
    controller: PlayerId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let mut objects = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        if engine.controller(*object) != Some(controller)
            || !engine.state.objects().get(*object).is_some_and(
                |state| matches!(&state.role, ObjectRole::Permanent(p) if !p.phased_out),
            )
        {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if !engine
            .pack
            .creature_type()
            .is_some_and(|kind| current.type_line.card_types.contains(&kind))
        {
            continue;
        }
        let toughness = current.toughness.ok_or(EngineFault::Characteristics)?.get();
        objects.push((*object, toughness));
    }
    Ok(vizier_engine::query_aggregate::minimum_keys(objects))
}

pub(super) fn is_program(engine: &MagicEngine, program: vizier_content_magic::ProgramId) -> bool {
    engine
        .pack
        .catalog()
        .program(program)
        .is_some_and(|program| {
            super::program_action::contains(&program.operations, ActionKind::Bolster)
        })
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    controller: PlayerId,
    amount: u16,
) -> Result<(), EngineFault> {
    if source.controller != controller {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let candidates = candidates(engine, controller)?;
    if candidates.is_empty() {
        return if source.chosen_object.is_none() {
            Ok(())
        } else {
            Err(EngineFault::InvalidResolutionEffect)
        };
    }
    let chosen = source
        .chosen_object
        .or_else(|| (candidates.len() == 1).then(|| candidates[0]))
        .filter(|chosen| candidates.contains(chosen))
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    super::source_counter::change_target(
        engine,
        &TargetRef::Object(chosen),
        vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
        i64::from(amount),
        sink.mutations,
    )
}

pub(super) fn current_spell_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    if !is_program(engine, spell.program) || !spell.choices.ordered_objects.is_empty() {
        return None;
    }
    candidates(engine, spell.controller).ok()
}

pub(super) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    spell: &SpellState,
) -> Option<MagicOutcome> {
    if !is_program(engine, spell.program) {
        return None;
    }
    if super::chosen_object_sequence::has_choice_tail(engine, object) {
        return Some(super::chosen_object_sequence::begin_prefix(
            engine, meta, object, spell,
        ));
    }
    let candidates = current_spell_candidates(engine, object)?;
    (!candidates.is_empty()).then(|| {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            object,
            spell.controller,
            candidates,
        )
    })
}

pub(super) fn finish_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    subject: super::in_flight::InFlightSubject,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let object = subject.object();
    let selected = selected.expect("mandatory bolster choice");
    if !current_spell_candidates(engine, object)
        .is_some_and(|candidates| candidates.contains(&selected))
    {
        return super::command::faulted(EngineFault::InvalidResolutionEffect);
    }
    let Some(ObjectRole::Spell(mut spell)) = engine
        .state
        .objects()
        .get(object)
        .map(|state| state.role.clone())
    else {
        return super::command::faulted(EngineFault::StackObject);
    };
    let Some(ability) = engine.spell_ability(object).cloned() else {
        return super::command::faulted(EngineFault::AbilityDefinition);
    };
    let before = spell.choices.clone();
    spell
        .choices
        .ordered_objects
        .push(ObjectReference::Live(selected));
    let mutation = crate::state::MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before),
        after: Box::new(spell.choices.clone()),
    };
    if super::chosen_object_sequence::has_choice_tail(engine, object)
        && engine.active_flow().stack.live_resolving() == Some(object)
    {
        return super::chosen_object_sequence::finish_choice_tail(
            engine,
            meta,
            object,
            &spell,
            vec![mutation],
        );
    }
    super::resolution_staged_spell::finish_program(
        engine,
        meta,
        object,
        &spell,
        &ability,
        ability.programs.resolution,
        super::resolve::StagedSpellPrelude {
            mutations: vec![mutation],
            ..super::resolve::StagedSpellPrelude::default()
        },
    )
}

#[cfg(test)]
#[path = "bolster_tests.rs"]
pub(crate) mod tests;
