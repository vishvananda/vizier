//! A requirement on the attacker, satisfied once by any legal block.

pub(crate) fn source_must_be_blocked() -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(crate::EffectSpec::StaticEffectDiscardMayTopdeck(
            crate::StaticRuleEffect::MustBeBlockedIfAble,
        )),
        "static.must_be_blocked_if_able",
        "combat.blocking_requirement",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn required_blocking_compiles_roundtrips_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for subject in ["This creature", "Generic Required Attacker"] {
            let oracle = format!("{subject} must be blocked if able.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f123",
                "name": "Generic Required Attacker", "layout": "normal",
                "mana_cost": "{2}", "type_line": "Creature", "oracle_text": oracle,
                "power": "2", "toughness": "3", "keywords": []
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
            assert_eq!(
                crate::decode_static_operation(&compiled.abilities[0].program),
                Ok(crate::StaticOperation::MustBeBlockedIfAble)
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let artifact =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode");
            assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert_eq!(
                report.plain_text(&pack.catalog).expect("render"),
                "This creature must be blocked if able."
            );
        }
        assert_eq!(
            vizier_rules::RestrictionKind::MustBeBlockedIfAble.tag(),
            124
        );
        assert_eq!(
            vizier_rules::RestrictionKind::from_tag(124),
            Some(vizier_rules::RestrictionKind::MustBeBlockedIfAble)
        );
    }
}
