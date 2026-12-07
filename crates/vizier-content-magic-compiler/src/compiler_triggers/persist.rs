//! Persist is a source-departure trigger with a captured successor and entry counter.
use crate::{AbilityAst, CounterKind, EffectSpec, TriggerConditionSpec};

pub(crate) fn persist() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = super::source_death_trigger_ast(EffectSpec::Primitive(
        crate::EffectPrimitive::MoveResolutionObject {
            object: 0,
            destination: crate::ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Battlefield,
                placement: crate::ZoneMovePlacement::Top,
            },
            entry: Some((CounterKind::MinusOneMinusOne, 1)),
        },
    ));
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.intervening_condition = Some(TriggerConditionSpec::SourceHasNoCounter {
            counter: CounterKind::MinusOneMinusOne,
        });
    }
    (ast, "keyword.persist", "keyword.persist")
}

#[cfg(test)]
pub(crate) mod tests;
