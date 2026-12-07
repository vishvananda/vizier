use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
};

pub(super) fn assert_fem_card_routes() {
    assert_storage_counter_mana_abilities_compile_and_render_from_typed_programs();
    assert_fem_land_and_mage_abilities_render_from_shared_typed_owners();
}

fn compile_and_render(source: &str) -> crate::DefinitionCatalog {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_oracle_fixture(source, &ruleset).expect("FEM card");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("FEM card ruleset");
    let catalog = build_catalog(vec![compiled], &linked).expect("FEM card catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    catalog
}

#[test]
fn random_pump_and_combat_payment_keep_typed_capture_contracts() {
    let orcish_text = "{1}: Flip a coin. If you win the flip, target Orc creature gets +2/+0 until end of turn. If you lose the flip, it gets -0/-2 until end of turn.";
    let orcish = compile_and_render(&format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000f06","name":"Generic Orcish Captain","layout":"normal","mana_cost":"{{R}}","type_line":"Creature — Orc Warrior","oracle_text":"{orcish_text}","power":"1","toughness":"1"}}"#,
    ));
    assert_eq!(
        RulesTextRenderer::new(&orcish, ReminderPolicy::None)
            .render_card(orcish.cards[0].id)
            .plain_text(&orcish)
            .expect("Orcish Captain rules text"),
        orcish_text,
    );
    let primary = orcish
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::LinkedReference)
        })
        .expect("random primary ability");
    assert!(primary.programs.continuous.iter().any(|program| {
        matches!(
            orcish.program(*program).map(crate::decode_static_operation),
            Some(Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            }))
        )
    }));
    assert_eq!(
        primary.captures,
        crate::compiler_continuous_captures::effect_captures(),
    );
    let branch = orcish
        .abilities
        .iter()
        .find(|ability| {
            ability
                .link
                .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
        })
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| orcish.program(program))
        .expect("random branch program");
    assert_eq!(
        branch.captures,
        crate::compiler_continuous_captures::effect_captures(),
    );

    let tidal_text = "{U}{U}: For each attacking creature without flying, its controller may pay {1}. If that player doesn't, creatures you control blocking that creature gain first strike until end of turn.";
    let tidal = compile_and_render(&format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000f07","name":"Generic Tidal Flats","layout":"normal","mana_cost":"{{U}}","type_line":"Enchantment","oracle_text":"{tidal_text}"}}"#,
    ));
    assert_eq!(
        RulesTextRenderer::new(&tidal, ReminderPolicy::None)
            .render_card(tidal.cards[0].id)
            .plain_text(&tidal)
            .expect("Tidal Flats rules text"),
        tidal_text,
    );
    let ability = tidal
        .abilities
        .iter()
        .find(|ability| ability.activation.is_some())
        .expect("Tidal Flats activation");
    let resolution = ability
        .programs
        .resolution
        .and_then(|program| tidal.program(program))
        .expect("Tidal Flats resolution");
    assert!(resolution.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CombatTargetPaymentChoice,
                ..
            }
        )
    }));
    let vizier_rules::ActionSuspension::TypedContinuationWithCaptures(captures) =
        vizier_rules::ActionKind::CombatTargetPaymentChoice
            .contract()
            .suspension
    else {
        panic!("combat payment must declare its retained captures")
    };
    let contribution = tidal
        .program(ability.programs.continuous[0])
        .expect("Tidal Flats contribution");
    assert_eq!(captures, contribution.captures.as_slice());
    assert_eq!(ability.captures, contribution.captures);
}

pub(super) fn assert_storage_counter_mana_abilities_compile_and_render_from_typed_programs() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000f01","name":"Generic Storage Land","layout":"normal","type_line":"Land","oracle_text":"{T}, Remove any number of storage counters from this land: Add {G} for each storage counter removed this way.","produced_mana":["G"]}"#;
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("storage land");
    assert!(matches!(
        compiled.abilities[0].spec.resolution_payment.as_ref(),
        Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::SourceCounters {
                counter: crate::CounterKind::Storage,
                amount: crate::ResolutionNumberExpression::ResolutionVariable { variable: 0 },
            },
            ..
        })
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = build_catalog(vec![compiled], &linked).expect("storage catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("storage rules text"),
        "{T}, Remove any number of storage counters from this land: Add {G} for each storage counter removed this way."
    );
}

pub(super) fn assert_fem_land_and_mage_abilities_render_from_shared_typed_owners() {
    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000f02","name":"Generic Hollow Land","layout":"normal","type_line":"Land","oracle_text":"This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {G} for each storage counter removed this way."}"#,
            "This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {G} for each storage counter removed this way.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000f03","name":"Generic Icatian Land","layout":"normal","type_line":"Land","oracle_text":"This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {W} for each storage counter removed this way."}"#,
            "This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {W} for each storage counter removed this way.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000f04","name":"Generic Sand Land","layout":"normal","type_line":"Land","oracle_text":"This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {U} for each storage counter removed this way."}"#,
            "This land enters tapped.\nYou may choose not to untap this land during your untap step.\nAt the beginning of your upkeep, if this land is tapped, put a storage counter on it.\n{T}, Remove any number of storage counters from this land: Add {U} for each storage counter removed this way.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000f05","name":"Generic Vodalian Mage","layout":"normal","type_line":"Creature — Wizard","oracle_text":"{U}, {T}: Counter target spell unless its controller pays {1}.","power":"1","toughness":"1"}"#,
            "{U}, {T}: Counter target spell unless its controller pays {1}.",
        ),
    ];
    let ruleset = default_ruleset().expect("ruleset");
    for (source, expected) in cases {
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("FEM source");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = build_catalog(vec![compiled], &linked).expect("FEM catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("FEM rules text"),
            expected
        );
    }
}
