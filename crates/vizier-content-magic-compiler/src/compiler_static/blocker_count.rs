//! The intrinsic maximum applies to a complete declaration, not a blocker pair.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        EffectSpec, ReminderPolicy, RulesTextRenderer, StaticRestriction, StaticRuleEffect,
    };

    pub(crate) fn blocker_limit_compiles_roundtrips_and_renders_with_other_abilities() {
        super::super::blocker_minimum::tests::minimum_three_compiles_roundtrips_and_renders();
        let ruleset = crate::default_ruleset().unwrap();
        for text in [
            "This creature can't be blocked by more than one creature.",
            "Flying\nThis creature can't be blocked by more than one creature.",
            "This creature can't be blocked by more than one creature.\nVigilance",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f721",
                "name": "Generic Solitary Combatant", "layout": "normal",
                "mana_cost": "{2}", "type_line": "Creature — Beast",
                "oracle_text": text, "power": "2", "toughness": "5"
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let catalog = &pack.catalog;
            assert!(catalog.programs.iter().any(|program| {
                crate::decode_static_restriction(program)
                    == Ok(StaticRestriction::CantBeBlockedByMoreThanOne)
            }));
            let report = RulesTextRenderer::new(catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(catalog).unwrap(), text);
        }
    }

    pub(crate) fn blocker_limit_rejects_invalid_operands() {
        super::super::blocker_minimum::tests::minimum_three_rejects_invalid_operands();
        let effect =
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::CantBeBlockedByMoreThanOne);
        let mut program = crate::compiler_static::lower_effect(&effect).unwrap();
        let vizier_rules::Operation::EmitRestriction { inputs, .. } = &mut program.operations[0]
        else {
            panic!("restriction")
        };
        inputs.push(vizier_rules::Register::new(0, vizier_rules::ValueType::Int));
        assert!(crate::decode_static_restriction(&program).is_err());
    }
}
