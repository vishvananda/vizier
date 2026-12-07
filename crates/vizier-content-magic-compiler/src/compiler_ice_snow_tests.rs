use crate::{
    AbilityAst, CardTypeChangeMode, EffectCondition, EffectDuration, EffectRecipient, EffectSpec,
    PermanentType, TargetSpecPredicate,
};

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
    assert!(matches!(
        &mammoths.abilities[0].ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Conditional {
                condition: EffectCondition::SourceControllerControlsSnowLand,
                effect,
                otherwise: None,
            }] if matches!(effect.as_ref(), EffectSpec::StaticPowerToughness {
                keyword: Some(crate::GrantedKeyword::Trample),
                ..
            }))
    ));
    assert_ice_snow_land_animation_targets_a_snow_land_and_keeps_it_a_land();
}

pub(crate) fn assert_ice_snow_land_animation_targets_a_snow_land_and_keeps_it_a_land() {
    let card = crate::compile_oracle_fixture(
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
    assert!(matches!(
        &card.abilities[0].ast,
        AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            duration: Some(EffectDuration::UntilEndOfTurn),
            ..
        } if activation.taps_source
            && matches!(targets.as_slice(), [target]
                if matches!(&target.predicate,
                    TargetSpecPredicate::PermanentCharacteristics {
                        required_types,
                        required_supertypes,
                        ..
                    } if required_types == &[PermanentType::Land]
                        && required_supertypes == &["Snow"]
                ))
            && matches!(effects.as_slice(), [
                EffectSpec::ChangeCardTypes {
                    recipient: EffectRecipient::Target,
                    card_types,
                    subtype: None,
                    type_change: CardTypeChangeMode::RetainExisting,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { recipient: EffectRecipient::Target, .. }),
            ] if card_types == &[PermanentType::Creature])
    ));
}
