use crate::{
    EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate, build_catalog, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn assert_activated_fixed_damage_targets_opponent_and_renders() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000005101",
        "name": "Generic Opponent Pinger", "layout": "normal",
        "mana_cost": "{1}{R}", "type_line": "Creature — Archer",
        "oracle_text": "{1}, {T}: This creature deals 1 damage to target opponent.",
        "power": "1", "toughness": "3"
    })
    .to_string();
    let compiled =
        crate::compile_oracle_fixture(&source, &ruleset).expect("opponent damage activation");
    let spec = &compiled.abilities[0].spec;
    assert!(spec.activation.is_some());
    let targets = &spec.targets;
    let effects = &spec.effects;
    assert!(
        matches!(targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::OpponentPlayer)
    );
    assert!(matches!(
        effects.as_slice(),
        [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(1),
            recipient: EffectRecipient::Target
        })]
    ));
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "{1}, {T}: This creature deals 1 damage to target opponent."
    );
}

pub(crate) fn assert_fixed_opponent_damage_triggers_compile_and_render() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, text) in [
        "Whenever another creature you control enters, this creature deals 1 damage to target opponent.",
        "Whenever a player casts their second spell each turn, this creature deals 2 damage to target opponent.",
        "Whenever another Villain and/or artifact you control enters, this creature deals 1 damage to target opponent.",
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 5102 + index),
            "name": "Generic Opponent Damager", "layout": "normal",
            "mana_cost": "{1}{R}", "type_line": "Creature — Archer",
            "oracle_text": text, "power": "1", "toughness": "3"
        }).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
        let spec = &compiled.abilities[0].spec;
        assert!(spec.trigger.is_some());
        assert!(matches!(spec.targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::OpponentPlayer));
        assert!(matches!(spec.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { recipient: EffectRecipient::Target, .. })]));
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}
