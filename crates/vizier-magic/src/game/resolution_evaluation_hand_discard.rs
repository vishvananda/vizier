//! Resume the verified suffix after the revealed discard has committed.
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Capability};

pub(in crate::game) fn has_hand_discard_tail(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .rules_query()
        .stack_spell(object)
        .and_then(|spell| engine.pack.catalog().program(spell.program))
        .is_some_and(|program| {
            [
                ActionKind::RevealHandDiscardByChooser,
                ActionKind::ReorderRegionTop,
            ]
            .into_iter()
            .all(|kind| {
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(kind))
            })
        })
}

pub(in crate::game) fn begin_after_hand_discard(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    prefix: BoundaryPlan,
) -> MagicOutcome {
    let prepared = (|| {
        let context = super::context::Context::load(engine.rules_query(), object)?;
        let mut evaluation = context.new_evaluation(engine.rules_query())?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
        if chunk.complete
            || !matches!(
                chunk.effects.as_slice(),
                [ProgramEffect::CoreAction(
                    CoreActionEffect::TargetHandDiscardByChooser { reveal: true, .. }
                )]
            )
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        Ok(evaluation)
    })();
    match prepared {
        Ok(evaluation) => super::run(
            engine,
            meta,
            object,
            evaluation,
            Some(super::Prefix::FinishRequest(prefix)),
        ),
        Err(error) => faulted(error),
    }
}
