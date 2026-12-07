use super::*;

pub(crate) fn chosen_x_damage_compiles_round_trips_and_renders() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, kind, cost, prefix, suffix) in [
        ("Generic Variable Bolt", "Sorcery", "{X}{R}", "", ""),
        ("Generic Variable Flash", "Instant", "{X}{R}{R}", "", ""),
        (
            "Generic Variable Drain",
            "Sorcery",
            "{X}{W}{B}",
            "",
            " You gain X life.",
        ),
        (
            "Generic Reusable Bolt",
            "Sorcery",
            "{X}{R}{R}",
            "Buyback {3}\n",
            "",
        ),
    ] {
        let oracle = format!("{prefix}{name} deals X damage to any target.{suffix}");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ca01",
            "name": name, "layout": "normal", "type_line": kind,
            "mana_cost": cost, "oracle_text": oracle,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
        let spec = &compiled.abilities[0].spec;
        assert_eq!(spec.targets.len(), 1);
        assert_eq!(spec.targets[0].predicate, TargetSpecPredicate::Any);
        assert_eq!(
            spec.effects[0],
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::Target,
            })
        );
        assert_eq!(spec.effects.len(), if suffix.is_empty() { 1 } else { 2 });
        if !suffix.is_empty() {
            assert_eq!(
                spec.effects[1],
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::AbilityController,
                })
            );
        }
        assert_eq!(compiled.card.faces[0].buyback.is_some(), !prefix.is_empty());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        assert_eq!(catalog, loaded.catalog);
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("render"), oracle);
    }
}
