use crate::EffectCondition;

fn card_source(
    oracle_id: &str,
    name: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    power: Option<&str>,
    toughness: Option<&str>,
) -> String {
    serde_json::json!({
        "oracle_id": oracle_id,
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": type_line,
        "oracle_text": oracle_text,
        "power": power,
        "toughness": toughness,
        "keywords": [],
    })
    .to_string()
}

pub(crate) fn assert_ice_snow_landwalk_and_snow_condition_lower_to_typed_ir() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (oracle_id, name, text, subtype) in [
        (
            "00000000-0000-4000-8000-000000000280",
            "Any Rime Dryad",
            "Snow forestwalk (This creature can't be blocked as long as defending player controls a snow Forest.)",
            "Forest",
        ),
        (
            "00000000-0000-4000-8000-000000000281",
            "Any Lim-Dûl",
            "Snow swampwalk (This creature can't be blocked as long as defending player controls a snow Swamp.)",
            "Swamp",
        ),
    ] {
        let card = crate::compile_oracle_fixture(
            &card_source(
                oracle_id,
                name,
                "{2}{B}",
                "Creature — Dryad",
                text,
                Some("2"),
                Some("2"),
            ),
            &ruleset,
        )
        .expect("snow landwalk compiles");
        assert_eq!(card.abilities.len(), 1);
        assert_eq!(
            crate::decode_static_restriction(&card.abilities[0].program),
            Ok(crate::StaticRestriction::SnowLandwalkSubtype {
                subtype: subtype.to_owned(),
            })
        );
    }

    let mammoths = crate::compile_oracle_fixture(
        &card_source(
            "00000000-0000-4000-8000-000000000282",
            "Any Mammoths",
            "{1}{G}{G}",
            "Creature — Elephant",
            "This creature has trample as long as you control a snow land.",
            Some("3"),
            Some("2"),
        ),
        &ruleset,
    )
    .expect("snow condition compiles");
    let ability = &mammoths.abilities[0];
    assert_eq!(
        ability.static_condition,
        Some(EffectCondition::SourceControllerControlsSnowLand)
    );
    assert!(ability.keywords.contains(&crate::GrantedKeyword::Trample));
    assert_ice_snow_land_animation_targets_a_snow_land_and_keeps_it_a_land();
}

pub(crate) fn assert_ice_snow_land_animation_targets_a_snow_land_and_keeps_it_a_land() {
    let card = crate::compiler::compile_oracle_fixture(
        &card_source(
            "00000000-0000-4000-8000-000000000283",
            "Any Snow Conjurer",
            "{1}{U}",
            "Creature — Human Wizard",
            "{T}: Target snow land becomes a 2/2 creature until end of turn. It's still a land.",
            Some("0"),
            Some("2"),
        ),
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("snow land animation compiles");
    let ability = &card.abilities[0];
    assert!(
        ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.taps_source)
    );
    assert!(matches!(ability.spec.targets.as_slice(),
        [crate::TargetSpec { predicate: crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(filters), inputs,
        }, .. }] if filters.len() == 2
            && filters.contains(&vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Land.runtime_bit()))
            && filters.contains(&vizier_rules::ObjectPredicate::Supertype(crate::Supertype::Snow.runtime_tag()))
            && inputs.is_empty()
    ));
    let linked = crate::ruleset_for_cards(
        &crate::default_ruleset().expect("ruleset"),
        std::slice::from_ref(&card),
    )
    .expect("snow animation ruleset");
    linked
        .verify(&ability.program)
        .expect("snow animation program");
}
