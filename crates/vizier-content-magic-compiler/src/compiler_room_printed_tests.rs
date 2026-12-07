//! The exact pinned printed faces, including their complete Oracle abilities.
use crate::{
    ReminderPolicy, RulesTextRenderer, TriggerEventKind, build_catalog, default_ruleset,
    ruleset_for_cards,
};

#[test]
fn printed_grand_entryway_compiles_both_door_triggers_and_renders() {
    let source = include_str!("compiler_room_printed_testdata.json");
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(source, &rules).expect("both printed Room faces");
    let door_triggers = card
        .abilities
        .iter()
        .filter(|ability| {
            matches!(
                &ability.ast,
                crate::AbilityAst::TriggeredEffects { trigger, .. }
                    if trigger.event == TriggerEventKind::RoomDoorUnlocked
            )
        })
        .count();
    assert_eq!(door_triggers, 2, "one ability for each printed face");
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked)
        .expect("printed door triggers pass cardpack admission");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
}

#[test]
fn printed_room_door_admission_rejects_forged_trigger_shapes() {
    let rules = default_ruleset().unwrap();
    let card =
        crate::compile_oracle_fixture(include_str!("compiler_room_printed_testdata.json"), &rules)
            .unwrap();
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let index = catalog
        .abilities
        .iter()
        .position(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::RoomDoorUnlocked)
        })
        .unwrap();

    let mut wrong_subject = catalog.clone();
    wrong_subject.abilities[index]
        .trigger
        .as_mut()
        .unwrap()
        .subject = crate::TriggerSubject::Any;
    assert!(vizier_content_magic::validate_catalog(&wrong_subject, &linked).is_err());

    let mut wrong_controller = catalog.clone();
    wrong_controller.abilities[index]
        .trigger
        .as_mut()
        .unwrap()
        .controller_scope = crate::TriggerControllerScope::Any;
    assert!(vizier_content_magic::validate_catalog(&wrong_controller, &linked).is_err());

    let mut wrong_layout = catalog.clone();
    wrong_layout.cards[0].layout = crate::Layout::Normal;
    assert!(vizier_content_magic::validate_catalog(&wrong_layout, &linked).is_err());
}

#[test]
fn printed_glassworks_compiles_targeted_unlock_and_controller_end_step_damage() {
    let source = include_str!("compiler_room_damage_testdata.json");
    let rules = default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(source, &rules).expect("both printed Room faces");
    let door = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                &ability.ast,
                crate::AbilityAst::TriggeredEffects { trigger, .. }
                    if trigger.event == TriggerEventKind::RoomDoorUnlocked
            )
        })
        .expect("unlock trigger");
    let crate::AbilityAst::TriggeredEffects {
        targets, effects, ..
    } = &door.ast
    else {
        unreachable!()
    };
    assert!(matches!(targets.as_slice(), [target]
    if matches!(&target.predicate, crate::TargetSpecPredicate::PermanentCharacteristics {
        controller: crate::TargetSpecControllerRelation::OpponentOfSourceController, ..
    })));
    assert!(matches!(
        effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::DealDamage {
                amount: crate::NumberExpr::Constant(4),
                recipient: crate::EffectRecipient::Target,
                ..
            }
        )]
    ));
    assert!(card.abilities.iter().any(|ability| matches!(
        &ability.ast,
        crate::AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.event == TriggerEventKind::StepOrPhase
            && trigger.step == Some(crate::TriggerStep::End)
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && matches!(effects.as_slice(), [crate::EffectSpec::OpponentDamage {
                amount: crate::NumberExpr::Constant(1)
            }])
    )));
    let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("printed Room admission");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
}

#[test]
fn room_fixed_damage_lowering_is_independent_of_printed_name() {
    let original = include_str!("compiler_room_damage_testdata.json");
    let renamed = original
        .replace("Glassworks", "Test Room One")
        .replace("Shattered Yard", "Test Room Two")
        .replace(
            "4122720b-cad9-4ebb-b458-be71411c21e3",
            "00000000-0000-4000-8000-000000000987",
        );
    crate::compile_oracle_fixture(&renamed, &default_ruleset().unwrap())
        .expect("lowering depends on typed rules, not the card name or UUID");
}
