use super::default_ruleset;
use crate::{
    AbilityAst, AbilityZone, CharacteristicCount, CharacteristicExpression, EffectCondition,
    EffectSpec, StaticOperation, StaticPermanentSelector,
};

#[test]
fn characteristic_defining_counts_compile_without_card_identity_dispatch() {
    crate::compiler_chroma::tests::chroma_generic_forms_compile_render_and_round_trip();
    crate::compiler_cost_modifier_graveyard::tests::graveyard_variants_compile_render_and_artifact_round_trip();
    crate::compiler_party::tests::party_variants_compile_render_and_artifact_round_trip();
    crate::compiler_selected_count::tests::subtype_counts_use_typed_selection_and_roundtrip_the_program();
    crate::compiler_vivid::tests::vivid_variants_compile_render_and_round_trip();
    crate::characteristic_creature_count_tests::creature_counts_compile_decode_render_and_round_trip();
    crate::characteristic_land_count_tests::land_counts_compile_decode_render_and_round_trip();
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000601","name":"Any Rats","layout":"normal","type_line":"Creature — Rat","oracle_text":"Any Rats's power and toughness are each equal to the number of creatures named Any Rats on the battlefield.","power":"*","toughness":"*"}"#,
            CharacteristicCount::BattlefieldCreaturesNamedSource,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000602","name":"Any Warlord","layout":"normal","type_line":"Creature — Human","oracle_text":"Any Warlord's power and toughness are each equal to the number of non-Wall creatures you control.","power":"*","toughness":"*"}"#,
            CharacteristicCount::SourceControllerNonWallCreatures,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000603","name":"Any Nightmare","layout":"normal","type_line":"Creature — Nightmare","oracle_text":"Any Nightmare's power and toughness are each equal to the number of Swamps you control.","power":"*","toughness":"*"}"#,
            CharacteristicCount::SourceControllerSwamps,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000607","name":"Any Snow Count","layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Wall","oracle_text":"Any Snow Count's power and toughness are each equal to the number of snow lands you control.","power":"*","toughness":"*"}"#,
            CharacteristicCount::SourceControllerSnowLands,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000606","name":"Any Chosen Count","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Creature — Human Knight","oracle_text":"As this creature enters, choose an opponent.\nAny Chosen Count's power and toughness are each equal to the number of creatures the chosen player controls.","power":"*","toughness":"*"}"#,
            CharacteristicCount::ChosenPlayerCreatures,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000608","name":"Any Artifact Graveyard Count","layout":"normal","type_line":"Creature — Construct","oracle_text":"Any Artifact Graveyard Count's power and toughness are each equal to the number of artifact cards in all graveyards.","power":"*","toughness":"*"}"#,
            CharacteristicCount::AllGraveyardArtifactCards,
        ),
    ];
    for (source, expected) in sources {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("characteristic count");
        let ability = compiled.abilities.last().expect("count ability");
        assert!(matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [Some(CharacteristicExpression::Count(power)), Some(CharacteristicExpression::Count(toughness))], keys: std::marker::PhantomData } })] if *power == expected && *toughness == expected)
        ));
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::DefinePowerToughness {
                power: Some(CharacteristicExpression::Count(expected)),
                toughness: Some(CharacteristicExpression::Count(expected)),
            })
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::DefinePowerToughness,
                ..
            }
        )));
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(ability.spec.active_zones, [AbilityZone::Any]);
    }
    chosen_player_creature_count_renders_and_round_trips_with_its_offset();
    characteristic_defining_axes_support_graveyards_and_other_subtype_creatures();
    snow_devil_compiles_blocking_snow_condition_as_typed_static_data();
    snow_land_riders_compile_to_query_then_conditional_proposals();
    crate::compiler_domain::tests::domain_variants_compile_and_render_from_typed_effects();
    crate::compiler_count_scaled::tests::artifact_count_variants_compile_decode_and_render_without_identity();
    crate::compiler_count_scaled::tests::scaled_count_decoder_rejects_wrong_dataflow();
    crate::compiler_static_color_power_toughness::tests::
        other_color_power_toughness_excludes_only_the_source();
    crate::compiler_static_color_power_toughness::tests::
        noncolor_power_toughness_excludes_creatures_of_that_color();
}

fn snow_devil_compiles_blocking_snow_condition_as_typed_static_data() {
    let source = r#"{"oracle_id":"e743b4ec-65bf-4e8d-ad87-6746a2e6ba73","name":"Snow Devil","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has flying.\nEnchanted creature has first strike as long as it's blocking and you control a snow land.","colors":["U"],"keywords":["Enchant"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("Snow Devil compiles");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.source.contains("first strike"))
        .expect("conditional static ability");
    let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
        panic!("static effects");
    };
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerControlsSnowLand,
            effect,
            otherwise: None,
        },
    ] = effects.as_slice()
    else {
        panic!("blocking snow condition");
    };
    let EffectSpec::StaticPowerToughness {
        selector: StaticPermanentSelector { blocking, .. },
        keyword: Some(crate::GrantedKeyword::FirstStrike),
        ..
    } = effect.as_ref()
    else {
        panic!("blocking selector");
    };
    assert!(*blocking);
}

fn snow_land_riders_compile_to_query_then_conditional_proposals() {
    for (name, oracle_text) in [
        (
            "Icequake",
            "Destroy target land. If that land was a snow land, Icequake deals 1 damage to that land's controller.",
        ),
        (
            "Thermokarst",
            "Destroy target land. If that land was a snow land, you gain 1 life.",
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-00000000{:04x}","name":"{name}","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Sorcery","oracle_text":"{oracle_text}","colors":["R"]}}"#,
            if name == "Icequake" { 0x841 } else { 0x842 }
        );
        let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("snow-land rider compiles");
        let program = &compiled.abilities[0].program;
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::TargetIsSnow,
                ..
            }
        )));
        assert!(
            program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::If { .. }))
        );
    }
}

fn characteristic_defining_axes_support_graveyards_and_other_subtype_creatures() {
    let ruleset = default_ruleset().expect("ruleset");
    let sources = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000615","name":"Any Lhurgoyf","layout":"normal","type_line":"Creature — Lhurgoyf","oracle_text":"Any Lhurgoyf's power is equal to the number of creature cards in all graveyards and its toughness is equal to that number plus 1.","power":"*","toughness":"1+*"}"#,
            Some(CharacteristicExpression::Count(
                CharacteristicCount::AllGraveyardCreatureCards,
            )),
            Some(CharacteristicExpression::Add(
                Box::new(CharacteristicExpression::Count(
                    CharacteristicCount::AllGraveyardCreatureCards,
                )),
                Box::new(CharacteristicExpression::Constant(1)),
            )),
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000616","name":"Any Pestilence Rats","layout":"normal","type_line":"Creature — Rat","oracle_text":"Any Pestilence Rats's power is equal to the number of other Rats on the battlefield.","power":"*","toughness":"3"}"#,
            Some(CharacteristicExpression::OtherBattlefieldSubtype(
                "Rat".to_owned(),
            )),
            None,
        ),
    ];
    for (source, expected_power, expected_toughness) in sources {
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("characteristic axes");
        let ability = compiled.abilities.last().expect("characteristic ability");
        let [EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions })] =
            ability.spec.effects.as_slice()
        else {
            panic!("shared characteristic definition");
        };
        assert_eq!(
            definitions
                .entries()
                .map(|(key, value)| (key, value.clone()))
                .collect::<Vec<_>>(),
            [
                (crate::MagicCharacteristic::Power, expected_power.clone()),
                (
                    crate::MagicCharacteristic::Toughness,
                    expected_toughness.clone()
                ),
            ]
        );
        assert!(matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if effects.as_slice() == [crate::EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [expected_power.clone(), expected_toughness.clone()], keys: std::marker::PhantomData } })]
        ));
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::DefinePowerToughness {
                power: expected_power,
                toughness: expected_toughness,
            })
        );
    }
}

/// The chosen-player count keeps its Oracle wording and its `1 plus` offset
/// in the rendered rules text.
fn chosen_player_creature_count_renders_and_round_trips_with_its_offset() {
    let ruleset = default_ruleset().expect("ruleset");
    let oracle_text = "As this creature enters, choose an opponent.\nAny Chosen Count's power and toughness are each equal to 1 plus the number of creatures the chosen player controls.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000607",
        "name": "Any Chosen Count",
        "layout": "normal",
        "mana_cost": "{2}{W}{W}",
        "type_line": "Creature — Human Knight",
        "oracle_text": oracle_text,
        "power": "1+*",
        "toughness": "1+*",
    })
    .to_string();
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("offset chosen count");
    let expected = CharacteristicExpression::Add(
        Box::new(CharacteristicExpression::Constant(1)),
        Box::new(CharacteristicExpression::Count(
            CharacteristicCount::ChosenPlayerCreatures,
        )),
    );
    let ability = compiled.abilities.last().expect("count ability");
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::DefinePowerToughness {
            power: Some(expected.clone()),
            toughness: Some(expected),
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked chosen-count ruleset");
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("rules text");
    assert_eq!(text, oracle_text);
    // The chosen-player count is its own selector, distinct from the other
    // creature counts and from a stored entry number.
    let controller = source.replace(
        "the number of creatures the chosen player controls",
        "the number of non-Wall creatures you control",
    );
    let controller =
        crate::compile_oracle_fixture(&controller, &ruleset).expect("controller count");
    assert_ne!(
        controller.abilities.last().expect("count ability").program,
        ability.program
    );
}

#[test]
fn characteristic_expressions_compose_count_arithmetic_before_power_toughness() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000604","name":"Any Avenger","layout":"normal","type_line":"Creature — Treefolk","oracle_text":"Any Avenger's power and toughness are each equal to 1 plus the number of artifacts your opponents control.","power":"1+*","toughness":"1+*"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("characteristic expression");
    let ability = compiled.abilities.last().expect("characteristic ability");
    let expression = CharacteristicExpression::Add(
        Box::new(CharacteristicExpression::Constant(1)),
        Box::new(CharacteristicExpression::Count(
            CharacteristicCount::OpponentsArtifacts,
        )),
    );
    assert!(matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if effects == &[crate::EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [Some(expression.clone()), Some(expression.clone())], keys: std::marker::PhantomData } })]
    ));
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::DefinePowerToughness {
            power: Some(expression.clone()),
            toughness: Some(expression),
        })
    );
    assert_eq!(
        ability
            .program
            .operations
            .iter()
            .filter(|operation| matches!(operation, vizier_rules::Operation::Query { .. }))
            .count(),
        1,
        "equal power and toughness expressions share one count query"
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::CheckedAdd { .. }))
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::DefinePowerToughness,
            ..
        }
    )));
}

#[test]
fn characteristic_expressions_and_power_toughness_axes_are_independent() {
    let stored = CharacteristicExpression::StoredInteger {
        slot: 3,
        default: 0,
    };
    let toughness = CharacteristicExpression::Subtract(
        Box::new(CharacteristicExpression::Constant(7)),
        Box::new(stored.clone()),
    );

    let power_program = crate::characteristic_count::program(Some(&stored), None);
    assert_eq!(
        crate::decode_static_operation(&power_program),
        Ok(StaticOperation::DefinePowerToughness {
            power: Some(stored),
            toughness: None,
        })
    );

    let toughness_program = crate::characteristic_count::program(None, Some(&toughness));
    assert_eq!(
        crate::decode_static_operation(&toughness_program),
        Ok(StaticOperation::DefinePowerToughness {
            power: None,
            toughness: Some(toughness),
        })
    );
    assert!(
        toughness_program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::CheckedSubtract { .. }))
    );
    assert!(
        toughness_program
            .operations
            .iter()
            .all(|operation| !matches!(
                operation,
                vizier_rules::Operation::CheckedSubtractFloorZero { .. }
            ))
    );
}

#[test]
fn stored_integer_characteristics_compile_without_card_identity_dispatch() {
    stored_integer_timing_keeps_entry_and_resolution_admission_separate();
    crate::compiler_read_ahead_tests::metadata_case_and_chapter_bounds_survive_artifact_and_text_roundtrips();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000605","name":"Any Variable Construct","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nAny Variable Construct's power is equal to the last chosen number and its toughness is equal to 7 minus that number.","power":"*","toughness":"7-*"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("stored integer characteristic");

    assert!(compiled.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
                timing: crate::StoredIntegerTiming::Entry,
                recipient: crate::EffectRecipient::Source,
                slot: 0,
                minimum: 0,
                maximum: 7,
                optional: false,
            })])
    )));
    assert!(compiled.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics { definitions: crate::CharacteristicValues { values: [Some(CharacteristicExpression::StoredInteger { slot: 0, default: 0 }), Some(CharacteristicExpression::Subtract(_, _))], keys: std::marker::PhantomData } })])
    )));
    assert!(compiled.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger { timing: crate::StoredIntegerTiming::Resolution, slot: 0, minimum: 0, maximum: 7, optional: true, .. })])
    )));
}

fn stored_integer_timing_keeps_entry_and_resolution_admission_separate() {
    use crate::{EffectPrimitive, EffectRecipient, EffectSpec, StoredIntegerTiming};

    let effect = |timing, recipient, optional, minimum, maximum| {
        EffectSpec::Primitive(EffectPrimitive::ChooseStoredInteger {
            timing,
            recipient,
            slot: 17,
            minimum,
            maximum,
            optional,
        })
    };
    let entry = effect(
        StoredIntegerTiming::Entry,
        EffectRecipient::Source,
        false,
        -5,
        12,
    );
    assert!(crate::compiler_static::lower_effect(&entry).is_some());
    for kind in [
        crate::AbilityKind::Static,
        crate::AbilityKind::Triggered,
        crate::AbilityKind::Activated,
        crate::AbilityKind::Spell,
    ] {
        assert!(crate::compiler_stored_integer::lower_effect(kind, &entry).is_none());
    }
    for invalid in [
        effect(
            StoredIntegerTiming::Entry,
            EffectRecipient::Target,
            false,
            -5,
            12,
        ),
        effect(
            StoredIntegerTiming::Entry,
            EffectRecipient::Source,
            true,
            -5,
            12,
        ),
        effect(
            StoredIntegerTiming::Entry,
            EffectRecipient::Source,
            false,
            12,
            -5,
        ),
    ] {
        assert!(crate::compiler_static::lower_effect(&invalid).is_none());
    }
    let resolution = effect(
        StoredIntegerTiming::Resolution,
        EffectRecipient::Source,
        true,
        -5,
        12,
    );
    assert!(crate::compiler_static::lower_effect(&resolution).is_none());
    assert!(
        crate::compiler_stored_integer::lower_effect(crate::AbilityKind::Static, &resolution)
            .is_none()
    );
    for (kind, expected) in [
        (
            crate::AbilityKind::Triggered,
            vizier_rules::ProgramKind::TriggerResolution,
        ),
        (
            crate::AbilityKind::Activated,
            vizier_rules::ProgramKind::Resolution,
        ),
        (
            crate::AbilityKind::Spell,
            vizier_rules::ProgramKind::Resolution,
        ),
    ] {
        assert_eq!(
            crate::compiler_stored_integer::lower_effect(kind, &resolution)
                .expect("resolution choice")
                .kind,
            expected
        );
    }
}
