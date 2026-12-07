//! CR 702.93: Oracle keyword lowering through ordinary death and return owners.
use crate::{AbilityAst, CounterKind, EffectSpec, TriggerConditionSpec};

pub(super) fn undying() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Primitive(
        crate::EffectPrimitive::MoveResolutionObject {
            object: 0,
            destination: crate::ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Battlefield,
                placement: crate::ZoneMovePlacement::Top,
            },
            entry: Some((CounterKind::PlusOnePlusOne, 1)),
        },
    ));
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.intervening_condition = Some(TriggerConditionSpec::SourceHasNoCounter {
            counter: CounterKind::PlusOnePlusOne,
        });
        trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ]));
    }
    (ast, "keyword.undying", "keyword.undying")
}

pub(super) fn finish_keywords(
    card: &mut crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "keyword.undying")
    {
        card.keywords.retain(|keyword| keyword != "Undying");
    } else if card.keywords.iter().any(|keyword| keyword == "Undying") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Undying requires its printed death trigger".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_undying_tests.rs"]
pub(crate) mod tests;
