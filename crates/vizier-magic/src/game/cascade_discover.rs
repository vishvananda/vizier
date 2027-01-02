//! The shared exile/cast procedure's discover limit and declined-hit destination.
use super::super::MagicEngine;
use crate::state::{ObjectReference, VariableId, ZoneKind};
use vizier_core::ObjectId;

pub(super) fn limit(engine: &MagicEngine, ability: &super::context::Context<'_>) -> Option<i64> {
    if let Some(request) = super::super::resolution_evaluation::discover_instruction(engine)
        && engine.in_flight.as_ref().is_some_and(|cursor| {
            cursor
                .evaluation
                .as_ref()
                .is_some_and(|evaluation| evaluation.program == ability.program)
        })
        && (engine.active_flow().stack.live_resolving() == Some(ability.object)
            || engine
                .in_flight
                .as_ref()
                .is_some_and(|cursor| cursor.subject.object_opt() == Some(ability.object)))
    {
        return Some(request.limit);
    }
    let (program, _) = engine.pack.verified_program(ability.program)?;
    match vizier_content_magic::discover_limit(program)? {
        vizier_content_magic::NumberExpr::Constant(limit) => Some(limit),
        vizier_content_magic::NumberExpr::Variable(
            vizier_content_magic::NumberVariable::ChosenX,
        ) => Some(ability.choices.variables.get(&VariableId(0))?.get()),
        _ => None,
    }
}

pub(super) fn hand_hit(
    engine: &MagicEngine,
    ability: &super::context::Context<'_>,
) -> Option<ObjectId> {
    let (card, _) = hit(engine, ability, limit(engine, ability)?)?;
    (!engine.pack.is_land(engine.card_definition(card)?)).then_some(card)
}

/// Rule 701.57c tests the mana value of the last card exiled. Exhausting
/// the library can leave a land last. Only the cast and hand procedures
/// additionally require a nonland (701.57a). Use the face in exile even
/// when the resulting spell will use a different face.
pub(super) fn hit(
    engine: &MagicEngine,
    ability: &super::context::Context<'_>,
    limit: i64,
) -> Option<(ObjectId, i64)> {
    let ObjectReference::Live(card) = ability.choices.ordered_objects.last()? else {
        return None;
    };
    let state = engine.state.active_object(*card)?;
    if state.location != engine.location(ZoneKind::Exile, None) {
        return None;
    }
    let value = engine
        .rules_query()
        .object_reference_mana_value(&ObjectReference::Live(*card))?
        .get();
    (value <= limit).then_some((*card, value))
}
