//! Rebuild the public choices between payment visits and at final destruction.
use super::{BoundaryPlan, MagicEngine, MagicOutcome, Phase, faulted, queries};
use crate::game::EngineFault;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn current(
    engine: &MagicEngine,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let spell = engine.rules_query().stack_spell(object)?;
    let context = queries::validated_progress(engine, object, &spell.choices)?;
    match context.phase {
        Phase::Order if chosen.is_empty() => Some((
            context.current_player()?,
            context.objects[context.object_index..].to_vec(),
        )),
        Phase::Destruction => {
            let error = super::plan_destruction(engine, &context, chosen).err()?;
            crate::game::resolution_evaluation::destruction::offered(engine, error).ok()
        }
        Phase::Order | Phase::Payment => None,
    }
}

pub(in crate::game) fn pending(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == InFlightSubject::ResolutionSpell(object)
            && matches!(&cursor.stage, InFlightStage::ObjectChoice { chosen, .. }
                if current(engine, object, chosen).is_some())
    })
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(spell) = engine.rules_query().stack_spell(object) else {
        return faulted(EngineFault::StackObject);
    };
    let Some(mut context) = queries::validated_progress(engine, object, &spell.choices) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    match context.phase {
        Phase::Order => {
            let Some(offset) = context.objects[context.object_index..]
                .iter()
                .position(|candidate| *candidate == selected)
            else {
                return faulted(EngineFault::InvalidInFlightChoices);
            };
            context
                .objects
                .swap(context.object_index, context.object_index + offset);
            context.phase = Phase::Payment;
            super::suspend(
                engine,
                cursor.meta,
                object,
                &context,
                BoundaryPlan::default(),
            )
        }
        Phase::Destruction => {
            let mut chosen = chosen.to_vec();
            chosen.push(selected);
            super::finish_unpaid(
                engine,
                cursor.meta,
                object,
                context,
                BoundaryPlan::default(),
                chosen,
            )
        }
        Phase::Payment => faulted(EngineFault::InvalidInFlightCursor),
    }
}

pub(in crate::game) fn prompt(engine: &MagicEngine, object: ObjectId) -> Option<&'static str> {
    pending(engine, object).then_some(())?;
    let spell = engine.rules_query().stack_spell(object)?;
    match super::parse_choices(&spell.choices)?.phase {
        Phase::Order => Some("Choose the next land to offer a payment for"),
        Phase::Destruction => Some("Choose how to replace this destruction"),
        Phase::Payment => None,
    }
}
