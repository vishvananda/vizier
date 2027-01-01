use super::*;

fn branch(amounts: &[i64], decider: &str, restriction: &str) -> ir::Program {
    let amount =
        |n| serde_json::json!({"Amount":{"color":"Blue","amount":{"kind":"Constant","args":n}}});
    let mana = if let [only] = amounts {
        amount(*only)
    } else {
        serde_json::json!({"ChooseOne": amounts.iter().map(|n| amount(*n)).collect::<Vec<_>>()})
    };
    serde_json::from_value(serde_json::json!({"instructions":[
            {"kind":"Optional","args":{
                "decider":{"kind":"ControllerOf","args":{"kind":decider}},
                "body":{"instructions":[{"kind":"Effect","args":{
                    "operation":{"kind":"AddMana","args":{
                        "players":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"EventSubject"}}},
                        "mana":mana,"restriction":{"Purpose":restriction}}},
                    "result":0}}]}
            }}
        ]})).unwrap()
}

fn condition() -> ir::Condition {
    serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{
        "object":{"kind":"EventSubject"},"filter":{"kind":"Supertype","args":"Snow"}
    }}))
    .unwrap()
}

fn scope() -> Scope {
    Scope {
        event_player: super::super::bindings::EventPlayer::ManaActivator {
            own: false,
            chosen_color: false,
        },
        whole_step: true,
        ..Scope::default()
    }
}

#[test]
fn observed_mana_choice_checks_each_operand_and_frame() {
    let normal = branch(&[1], "EventSubject", "CumulativeUpkeep");
    let snow = branch(&[1, 2], "EventSubject", "CumulativeUpkeep");
    let mut valid = scope();
    assert!(observed_snow_choice(
        &mut valid,
        &condition(),
        &snow,
        &normal,
        true
    ));
    assert_eq!(
        valid.snow_mana_bonus,
        Some(super::super::bindings::ObservedSnowBonus {
            color: crate::ManaColor::Blue,
            normal: 1,
            extra: 2
        })
    );
    assert_eq!(
        valid.mana_restriction,
        Some(crate::ManaSpendRestrictionSpec::cumulative_upkeep())
    );
    for bad in [
        branch(&[1, 1], "EventSubject", "CumulativeUpkeep"),
        branch(&[1, 2], "Source", "CumulativeUpkeep"),
        branch(&[1, 2], "EventSubject", "GenericCost"),
    ] {
        assert!(!observed_snow_choice(
            &mut scope(),
            &condition(),
            &bad,
            &normal,
            true
        ));
    }
    assert!(!observed_snow_choice(
        &mut Scope::default(),
        &condition(),
        &snow,
        &normal,
        true
    ));
    assert!(!observed_snow_choice(
        &mut scope(),
        &condition(),
        &snow,
        &normal,
        false
    ));
}

#[test]
fn snowfall_compiles_to_observed_mana_program_and_catalog() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"5ffed544-1656-4753-ac8f-ad8fb4442c7f","name":"Snowfall","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {U} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs.","keywords":["Cumulative upkeep"]}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| vizier_content_magic::SnowManaBonus::decode(&ability.program).is_some())
        .unwrap();
    let bonus = vizier_content_magic::SnowManaBonus::decode(&ability.program).unwrap();
    assert_eq!(
        (bonus.resource, bonus.normal, bonus.extra),
        (crate::ManaColor::Blue as i64, 1, 2)
    );
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AbilityActivated);
    assert_eq!(
        trigger.activation_kind_filter,
        crate::TriggerActivationKindFilter::Mana
    );
    assert_eq!(
        trigger.activation_cost_filter,
        crate::TriggerActivationCostFilter::TapsSource
    );
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::PermanentSubtype(
            "Island".to_owned()
        ))
    );
    assert!(ability.trigger_optional);
    assert_eq!(
        ability.trigger_captures,
        Some(vec![crate::TriggerCapture::ActivatedObject])
    );
    assert_eq!(
        ability.spec.resolution_mana_spend_restrictions,
        [crate::ManaSpendRestrictionSpec::cumulative_upkeep()]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
