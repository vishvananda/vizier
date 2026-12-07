//! CR 702.43: one entry replacement and one optional source-death counter placement.
use crate::{AbilityAst, CounterKind, EffectSpec, PermanentType, TargetSpecPredicate};

pub(super) fn modular(count: u32) -> Vec<(AbilityAst, &'static str, &'static str)> {
    abilities(entry_counters(count))
}

pub(super) fn modular_sunburst() -> Vec<(AbilityAst, &'static str, &'static str)> {
    abilities(EffectSpec::ManaColorsSpent {
        effect: Box::new(entry_counters(1)),
    })
}

fn entry_counters(count: u32) -> EffectSpec {
    EffectSpec::EntersWithCounters {
        counter: CounterKind::PlusOnePlusOne,
        count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(i64::from(count))),
    }
}

fn abilities(entry: EffectSpec) -> Vec<(AbilityAst, &'static str, &'static str)> {
    let counter = CounterKind::PlusOnePlusOne;
    let mut death = crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Primitive(
        crate::EffectPrimitive::ChangeObjectCounters {
            counter: Some(counter),
            amount: crate::CounterChangeAmount::SourceCount,
            recipient: crate::EffectRecipient::Target,
            optional: true,
        },
    ));
    if let AbilityAst::TriggeredEffects { targets, .. } = &mut death {
        targets.push(crate::ability_spec::one(
            TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Artifact, PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: crate::TargetSpecControllerRelation::Any,
                owner: crate::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            },
        ));
    }
    vec![
        (
            crate::ability_spec::static_effect_ast(entry),
            "keyword.modular.entry",
            "keyword.modular.entry",
        ),
        (death, "keyword.modular.death", "keyword.modular.death"),
    ]
}

pub(super) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Modular")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.modular.death")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Modular requires its printed numbered entry and death abilities".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_modular_tests.rs"]
pub(crate) mod tests;
