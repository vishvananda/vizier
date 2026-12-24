//! Admit the Equipment offer from the resolving spell and its committed pump.
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation, Program};

use crate::game::{EngineFault, MagicEngine};
use crate::state::{EffectKind, MagicEventKind, ObjectReference, RulesSource, TargetRef};

pub(in crate::game) fn host(engine: &MagicEngine, object: ObjectId) -> Option<ObjectId> {
    let query = engine.rules_query();
    let spell = query.stack_spell(object)?;
    let program = engine.pack.catalog().program(spell.program)?;
    if !has_attachment_tail(program) {
        return None;
    }
    let mut targets = spell.choices.targets();
    let TargetRef::Object(host) = targets.next()? else {
        return None;
    };
    targets.next().is_none().then_some(*host)
}

fn has_attachment_tail(program: &Program) -> bool {
    let [
        ..,
        Operation::If {
            then_operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        ..,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            ..
        },
        Operation::LoadCapture {
            capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            ..
        },
        Operation::ForEach {
            operations,
            maximum: 1,
            ..
        },
    ] = then_operations.as_slice()
    else {
        return false;
    };
    matches!(
        operations.as_slice(),
        [
            Operation::AsTarget { .. },
            Operation::ApplyAction {
                kind: ActionKind::AttachTargetToTarget,
                ..
            }
        ]
    )
}

/// The receipt already committed in the source's current resolving prefix.
/// Its identity, participant, captured target and numerical effect all match.
pub(super) fn has_committed_pump(
    engine: &MagicEngine,
    object: ObjectId,
    program: &Program,
) -> Result<bool, EngineFault> {
    if !has_attachment_tail(program) {
        return Ok(false);
    }
    let bad = EngineFault::InvalidInFlightCursor;
    let query = engine.rules_query();
    let shape = vizier_content_magic::optional_equipment_attachment::decode(program).ok_or(bad)?;
    let spell = query.stack_spell(object).ok_or(bad)?;
    let target = host(engine, object).ok_or(bad)?;
    let source = ObjectReference::Live(object);
    let matches = |effect: &crate::state::EffectState| {
        effect.source == RulesSource::Object(source.clone()) && effect.program == spell.program
    };
    let mut related = query.effects().filter(|(_, effect)| matches(effect));
    let (id, actual) = related.next().ok_or(bad)?;
    if related.next().is_some() {
        return Err(bad);
    }
    let MagicEventKind::EffectCreated(mut expected) = query.pump_effect(
        id,
        &source,
        spell.controller,
        spell.program,
        target,
        (shape.power, shape.toughness),
    ) else {
        return Err(bad);
    };
    let EffectKind::Continuous(expected_continuous) = &mut expected.kind else {
        return Err(bad);
    };
    expected.created_at = actual.created_at;
    for part in &mut expected_continuous.parts {
        part.timestamp = actual.created_at;
    }
    if expected.as_ref() != actual {
        return Err(bad);
    }
    Ok(true)
}
