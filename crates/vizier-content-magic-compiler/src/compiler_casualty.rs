//! CR 702.153: one optional power-bounded sacrifice and its cast-time copy trigger.
use crate::{AbilityAst, AbilityZone, EffectSpec, SpellCopySpec, TriggerConditionSpec};

pub(super) fn casualty(power: u16) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_cast_copy::cast_trigger(SpellCopySpec::SourceOnce);
    let AbilityAst::TriggeredEffects {
        trigger,
        active_zones,
        effects,
        ..
    } = &mut ast
    else {
        unreachable!("storm is a cast trigger")
    };
    trigger.subject = crate::TriggerSubject::Source;
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceCasualtyPaid(power));
    *active_zones = vec![AbilityZone::Stack];
    *effects = vec![EffectSpec::CopyTargetSpell(SpellCopySpec::SourceOnce)];
    (ast, "keyword.casualty", "keyword.casualty")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn numeric_costs_bind_the_sacrifice_threshold() {
        for power in [0, 1, 2, 3, u16::MAX] {
            let (
                AbilityAst::TriggeredEffects {
                    trigger, effects, ..
                },
                _,
                _,
            ) = casualty(power)
            else {
                panic!("trigger")
            };
            assert_eq!(
                trigger.intervening_condition,
                Some(TriggerConditionSpec::SourceCasualtyPaid(power))
            );
            assert_eq!(
                effects,
                [EffectSpec::CopyTargetSpell(SpellCopySpec::SourceOnce)]
            );
        }
    }

    pub(crate) fn independent_cost_instances_are_refused() {
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000015300", "name":"Generic Repeated Casualty", "layout":"normal", "type_line":"Instant", "oracle_text":"Casualty 1\nCasualty 2\nYou gain 3 life.", "keywords":["Casualty"]}).to_string();
        let error = crate::compile_json_line(&source, &rules).unwrap_err();
        assert!(error.diagnostics.iter().any(|diagnostic| diagnostic.detail
            == "multiple casualty instances need independent casting elections"));
    }

    pub(crate) fn oracle_copy_program_and_artifact_roundtrip() {
        crate::compiler_casualty_variable::tests::variable_cost_copy_exceptions_roundtrip();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Casualty 1\nDraw a card.",
            "Casualty 2\nCreate a 4/3 black Ogre Warrior creature token.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000015300", "name":"Generic Casualty Spell", "layout":"normal", "type_line":"Sorcery", "oracle_text":text, "keywords":["Casualty"]}).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert!(
                compiled.coverage.diagnostics.is_empty(),
                "{:?}",
                compiled.coverage.diagnostics
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
