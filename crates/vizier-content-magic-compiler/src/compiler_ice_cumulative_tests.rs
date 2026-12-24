use vizier_rules::Operation;

use crate::default_ruleset;

pub(crate) fn assert_chosen_landwalk_and_basic_land_mana_replacements_compile_typed() {
    let ruleset = default_ruleset().expect("ruleset");
    let presence = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000905","name":"Generic Chosen Landwalker","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Creature — Illusion","oracle_text":"At the beginning of your upkeep, choose a land type. This creature gains landwalk of the chosen type until end of turn.","power":"2","toughness":"2"}"#,
        &ruleset,
    )
    .expect("chosen landwalk");
    let trigger = presence
        .abilities
        .iter()
        .find(|ability| ability.intrinsic && ability.spec.trigger.is_some())
        .expect("landwalk trigger");
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::LandTypeOptions,
            ..
        }
    )));
    assert_eq!(
        crate::decode_static_operation(&trigger.continuous_programs[0]),
        Ok(crate::StaticOperation::GrantCapturedLandTypeLandwalk {
            target_capture: 0,
            land_type_capture: 1,
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&presence))
        .expect("chosen landwalk rules");
    let catalog = crate::build_catalog(vec![presence], &linked).expect("chosen landwalk catalog");
    let trigger = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Triggered)
        .expect("catalog landwalk trigger");
    let contribution_id = trigger
        .programs
        .continuous
        .first()
        .copied()
        .expect("catalog chosen-landwalk contribution");
    let contribution = catalog
        .program(contribution_id)
        .expect("catalog chosen-landwalk program");
    assert!(matches!(
        crate::decode_static_operation(contribution),
        Ok(crate::StaticOperation::GrantCapturedLandTypeLandwalk { .. })
    ));
    assert!(catalog.abilities.iter().all(|ability| {
        ability
            .static_contributions
            .iter()
            .all(|static_contribution| static_contribution.program != contribution_id)
    }));

    let singularity = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-0000-000000000906","name":"Generic Mana Singularity","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"If tapped for mana, Plains produce {R}, Islands produce {G}, Swamps produce {W}, Mountains produce {U}, and Forests produce {B} instead of any other type."}"#,
        &ruleset,
    )
    .expect("basic land mana replacement");
    assert_eq!(
        crate::decode_static_operations(&singularity.abilities[0].program),
        Ok(vec![
            crate::StaticOperation::ReplaceBasicLandMana {
                from: crate::BasicLandType::Plains,
                to: crate::ManaColor::Red,
            },
            crate::StaticOperation::ReplaceBasicLandMana {
                from: crate::BasicLandType::Island,
                to: crate::ManaColor::Green,
            },
            crate::StaticOperation::ReplaceBasicLandMana {
                from: crate::BasicLandType::Swamp,
                to: crate::ManaColor::White,
            },
            crate::StaticOperation::ReplaceBasicLandMana {
                from: crate::BasicLandType::Mountain,
                to: crate::ManaColor::Blue,
            },
            crate::StaticOperation::ReplaceBasicLandMana {
                from: crate::BasicLandType::Forest,
                to: crate::ManaColor::Black,
            },
        ])
    );
}

pub(crate) fn assert_cumulative_upkeep_land_payment_and_creature_entry_compile_typed() {
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000907","name":"Generic Polar Kraken","layout":"normal","mana_cost":"{8}{U}{U}{U}","type_line":"Creature — Kraken","oracle_text":"Trample\nThis creature enters tapped.\nCumulative upkeep—Sacrifice a land. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)","power":"11","toughness":"11","keywords":["Trample","Cumulative upkeep"]}"#,
        &default_ruleset().expect("ruleset"),
    )
    .expect("cumulative land payment");
    assert!(
        compiled
            .abilities
            .iter()
            .any(
                |ability| ability.program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SetObjectTapped,
                        ..
                    }
                ))
            )
    );
    let payment = compiled
        .abilities
        .iter()
        .find_map(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .and_then(|trigger| trigger.resolution_payment.as_ref())
        })
        .expect("cumulative upkeep payment");
    assert!(matches!(
        &payment.cost,
        crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            destination: crate::AbilityZone::Graveyard,
            selection,
            minimum: 0,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            exact_source_counter: Some(crate::CounterKind::Age),
            ..
        } if selection.permanent_types == [crate::PermanentType::Land]
            && selection.controller == Some(crate::TriggerPlayer::AbilityController)
    ));
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(
        compiled
            .abilities
            .iter()
            .filter_map(|ability| ability.payment_alternate_program.as_ref())
            .any(|program| program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::SacrificeObject,
                    ..
                }
            )))
    );
}
