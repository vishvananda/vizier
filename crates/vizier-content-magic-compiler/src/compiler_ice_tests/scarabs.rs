use super::*;

pub(super) fn ice_scarabs_compile_color_blocking_and_opponent_conditions() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_id, name, color, expected) in [
        (
            "2774d8b3-dc5f-4281-b4c5-cb003fef0ab2",
            "Black Scarab",
            crate::ManaColor::Black,
            "Enchant creature\nEnchanted creature can't be blocked by black creatures.\nEnchanted creature gets +2/+2 as long as an opponent controls a black permanent.",
        ),
        (
            "47c12d2f-b458-4848-9a01-0fc37ef3d942",
            "Blue Scarab",
            crate::ManaColor::Blue,
            "Enchant creature\nEnchanted creature can't be blocked by blue creatures.\nEnchanted creature gets +2/+2 as long as an opponent controls a blue permanent.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "layout": "normal",
            "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": format!(
                "Enchant creature\nEnchanted creature can't be blocked by {} creatures.\nEnchanted creature gets +2/+2 as long as an opponent controls a {} permanent.",
                match color {
                    crate::ManaColor::Black => "black",
                    crate::ManaColor::Blue => "blue",
                    _ => unreachable!(),
                },
                match color {
                    crate::ManaColor::Black => "black",
                    crate::ManaColor::Blue => "blue",
                    _ => unreachable!(),
                },
            ),
            "keywords": ["Enchant"],
            "colors": ["W"],
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect(name);
        assert_eq!(card.abilities.len(), 3);
        assert!(matches!(
            card.abilities[1].spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
                if effects == &[crate::StaticPermanentEffect::RestrictBlockersByColor(color)]
        ));
        assert!(matches!(
            card.abilities[2].spec.effects.as_slice(),
            [EffectSpec::Conditional {
                condition: crate::EffectCondition::OpponentControlsPermanent { color: actual },
                effect,
                otherwise: None,
            }] if *actual == color
                && matches!(effect.as_ref(), EffectSpec::StaticPowerToughness {
                    power: 2,
                    toughness: 2,
                    ..
                })
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked scarab ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("scarab catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("scarab rules text"),
            expected
        );
    }
}

pub(super) fn spectral_shield_composes_characteristics_and_spell_targeting() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle =
        "Enchant creature\nEnchanted creature gets +0/+2 and can't be the target of spells.";
    let source = serde_json::json!({
        "oracle_id": "37d9c065-598d-4ee3-abfc-625bd6169ff1",
        "name": "Spectral Shield",
        "layout": "normal",
        "mana_cost": "{1}{W}{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": oracle,
        "keywords": ["Enchant"],
        "colors": ["U", "W"],
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("Spectral Shield");
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
            if effects == &[
                crate::StaticPermanentEffect::ModifyPowerToughness {
                    power: 0,
                    toughness: 2,
                },
                crate::StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Spell,
                    permanent_types: Vec::new(),
                },
            ]
    )));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("linked Spectral Shield ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Spectral Shield catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), oracle);
}
