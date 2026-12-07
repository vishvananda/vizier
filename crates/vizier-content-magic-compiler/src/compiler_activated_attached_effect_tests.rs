use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

pub(crate) fn compiles_deviant_glee_and_flowstone_embrace_attached_effects() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let deviant_glee = crate::compile_json_line(
        r#"{"oracle_id":"13aeccd5-cca2-4249-904d-d5516f977440","name":"Deviant Glee","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+1 and has \"{R}: This creature gains trample until end of turn.\"","keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("Deviant Glee compiles");
    let flowstone_embrace = crate::compile_json_line(
        r#"{"oracle_id":"18a45b81-1946-4be6-8f2c-8c21d11c86f8","name":"Flowstone Embrace","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.","keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("Flowstone Embrace compiles");

    assert!(deviant_glee.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticGrantAbility { granted, .. }
            if matches!(granted.as_ref(), AbilityAst::ActivatedEffects {
                duration: Some(EffectDuration::UntilEndOfTurn),
                effects,
                ..
            } if effects.as_slice() == [EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Trample,
                recipient: EffectRecipient::Source,
            }])
    )));
    assert!(flowstone_embrace.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::ActivatedEffects {
            duration: Some(EffectDuration::UntilEndOfTurn),
            effects,
            ..
        } if effects.as_slice() == [EffectSpec::Pump {
            power: crate::NumberExpr::Constant(2),
            toughness: crate::NumberExpr::Constant(-2),
            recipient: EffectRecipient::AttachedObject,
        }]
    )));
    for (card, expected) in [
        (
            deviant_glee,
            "Enchant creature\nEnchanted creature gets +2/+1 and has \"{R}: This creature gains trample until end of turn.\"",
        ),
        (
            flowstone_embrace,
            "Enchant creature\n{T}: Enchanted creature gets +2/-2 until end of turn.",
        ),
    ] {
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), expected);
    }
}
