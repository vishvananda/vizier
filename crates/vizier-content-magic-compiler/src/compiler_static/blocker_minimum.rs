//! CR 509.1b: a complete blocker group has either zero or at least three members.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        EffectSpec, ReminderPolicy, RulesTextRenderer, StaticRestriction, StaticRuleEffect,
    };

    pub(crate) fn minimum_three_compiles_roundtrips_and_renders() {
        let ruleset = crate::default_ruleset().unwrap();
        for text in [
            "This creature can't be blocked except by three or more creatures.",
            "Flying\nThis creature can't be blocked except by three or more creatures.",
            "This creature can't be blocked except by three or more creatures.\nVigilance",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f722",
                "name": "Generic Group Evader", "layout": "normal",
                "mana_cost": "{2}", "type_line": "Creature", "oracle_text": text,
                "power": "4", "toughness": "6"
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            assert!(
                pack.catalog
                    .programs
                    .iter()
                    .any(|program| crate::decode_static_restriction(program)
                        == Ok(StaticRestriction::CantBeBlockedExceptByThreeOrMore))
            );
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }

    pub(crate) fn minimum_three_rejects_invalid_operands() {
        let effect = EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::CantBeBlockedExceptByThreeOrMore,
        );
        let mut program = crate::compiler_static::lower_effect(&effect).unwrap();
        let vizier_rules::Operation::EmitRestriction { inputs, .. } = &mut program.operations[0]
        else {
            panic!("restriction")
        };
        inputs.push(vizier_rules::Register::new(0, vizier_rules::ValueType::Int));
        assert!(crate::decode_static_restriction(&program).is_err());
        assert_eq!(
            vizier_rules::RestrictionKind::from_tag(131),
            Some(vizier_rules::RestrictionKind::CantBeBlockedExceptByThreeOrMore)
        );
        assert!(vizier_rules::RestrictionKind::from_tag(u8::MAX).is_none());
    }
}
