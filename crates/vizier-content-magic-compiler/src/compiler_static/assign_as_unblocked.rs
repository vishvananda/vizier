//! An assignment permission, not unblockability or a damage effect.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        EffectSpec, ReminderPolicy, RulesTextRenderer, StaticRestriction, StaticRuleEffect,
    };

    pub(crate) fn assert_contract() {
        assignment_permission_compiles_roundtrips_and_renders();
        assignment_permission_rejects_invalid_operands();
    }

    fn assignment_permission_compiles_roundtrips_and_renders() {
        let clause =
            "You may have this creature assign its combat damage as though it weren't blocked.";
        for text in [
            clause.to_owned(),
            format!("Flying\n{clause}"),
            format!("{clause}\nVigilance"),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f722",
                "name": "Generic Assignment Creature", "layout": "normal",
                "mana_cost": "{2}", "type_line": "Creature", "oracle_text": text,
                "power": "3", "toughness": "4"
            })
            .to_string();
            let compiled =
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            let artifact = crate::compile_cardpack_artifact(
                &source,
                &crate::draft_evidence(&[compiled]).unwrap(),
            )
            .unwrap();
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            assert!(
                pack.catalog
                    .programs
                    .iter()
                    .any(|program| crate::decode_static_restriction(program)
                        == Ok(StaticRestriction::MayAssignCombatDamageAsUnblocked))
            );
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
        assert_eq!(
            vizier_rules::RestrictionKind::from_tag(126),
            Some(vizier_rules::RestrictionKind::MayAssignCombatDamageAsUnblocked)
        );
        assert!(vizier_rules::RestrictionKind::from_tag(u8::MAX).is_none());
    }

    fn assignment_permission_rejects_invalid_operands() {
        let effect = EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::MayAssignCombatDamageAsUnblocked,
        );
        let mut program = crate::compiler_static::lower_effect(&effect).unwrap();
        let vizier_rules::Operation::EmitRestriction { inputs, .. } = &mut program.operations[0]
        else {
            panic!("restriction")
        };
        inputs.push(vizier_rules::Register::new(0, vizier_rules::ValueType::Int));
        assert!(crate::decode_static_restriction(&program).is_err());
    }
}
