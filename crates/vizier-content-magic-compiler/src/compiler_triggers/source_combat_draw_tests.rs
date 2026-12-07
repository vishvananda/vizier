use super::*;
use vizier_rules::{ProgramKind, ProposalKind};

pub(crate) fn assert_combat_draw_contract() {
    crate::compiler_aura_reincarnation::tests::assert_contract();
    super::super::attached_combat_draw::tests::attached_opponent_combat_damage_may_draw_compiles_and_renders();
    super::super::attached_combat_graveyard_return::tests::attached_combat_damage_optional_graveyard_return_compiles_and_renders();
    super::super::attached_damage_bounce::tests::attached_damage_returns_creature_of_damaged_player_and_renders();
    combat_draw_compiles_and_renders_without_card_identity();
    transform_back_face_combat_draw_compiles();
}

fn transform_back_face_combat_draw_compiles() {
    let source = include_str!("../../../../fixtures/cards/foundation-transform-combat-draw.jsonl");
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("transform combat draw");
    assert!(compiled.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if ability.face_index == 1
                && trigger.event == TriggerEventKind::Damage
                && trigger.subject == TriggerSubject::SourceCombatDamage
                && trigger.object_filter == Some(TargetSpecPredicate::Player)
                && effects == &[EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                }]
    )));
}

fn combat_draw_compiles_and_renders_without_card_identity() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for name in ["Generic Combat Scholar", "Unrelated Combat Witness"] {
        let text = "Whenever this creature deals combat damage to a player, draw a card.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000cd01",
            "name": name, "layout": "normal", "type_line": "Creature — Wizard",
            "oracle_text": text, "power": "2", "toughness": "3",
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("combat draw");
        let ability = &compiled.abilities[0];
        assert!(
            matches!(&ability.ast, AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == TriggerSubject::SourceCombatDamage
                && trigger.object_filter == Some(TargetSpecPredicate::Player)
                && effects == &[EffectSpec::TriggerPlayerDraw { player: TriggerPlayer::AbilityController, count: 1 }])
        );
        assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
        assert_eq!(
            ability.program.parameters,
            [
                Register::new(0, ValueType::Player),
                Register::new(2, ValueType::Player)
            ]
        );
        assert!(
            ability
                .program
                .operations
                .contains(&Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![
                        Register::new(2, ValueType::Player),
                        Register::new(1, ValueType::Int)
                    ],
                })
        );
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed decoding");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
        // Mechanic metadata cannot make a different typed draw render as this rule.
        for wrong_controller in [true, false] {
            let mut changed = catalog.clone();
            let id = changed.abilities[0]
                .programs
                .resolution
                .expect("resolution");
            let program = &mut changed.programs[usize::try_from(id.index()).expect("index")];
            if wrong_controller {
                if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[1] {
                    inputs[0] = Register::new(0, ValueType::Player);
                }
            } else if let Operation::ConstInt { value, .. } = &mut program.operations[0] {
                *value = 2;
            }
            let rendered = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
                .render_card(changed.cards[0].id);
            assert!(!rendered.is_complete());
        }
    }
}

#[test]
fn ingenious_infiltrator_interns_its_combat_damage_source_subtype() {
    let source = include_str!("../../../../fixtures/cards/ingenious-infiltrator-exact.jsonl");
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("exact Ingenious source");
    for (before, after) in [
        ("a Ninja you control", "a Ninja an opponent controls"),
        (
            "deals combat damage to a player",
            "deals damage to a player",
        ),
        (
            "deals combat damage to a player",
            "deals combat damage to a battle",
        ),
    ] {
        let unsupported = source.replace(before, after);
        assert_ne!(unsupported, source);
        assert!(
            crate::compile_oracle_fixture(&unsupported, &ruleset).is_err(),
            "{after}"
        );
    }
    let ability = compiled.abilities.iter().find(|ability| matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, .. }
            if matches!(&trigger.observation_condition,
                Some(crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(name))
                    if name == "Ninja")
    )).expect("controlled Ninja combat trigger");
    let mut other = ability.ast.clone();
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut other else {
        unreachable!()
    };
    trigger.observation_condition = Some(
        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype("Rogue".into()),
    );
    assert_ne!(
        crate::hash::ability_ast_hash(&ability.ast),
        crate::hash::ability_ast_hash(&other)
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    crate::catalog_ability_shapes(&catalog).expect("typed trigger shape");
    assert!(catalog.abilities.iter().any(|ability| {
        ability.trigger.as_ref().is_some_and(|trigger| {
            if let vizier_content_magic::TriggerSubject::ControlledCreatureSubtypeCombatDamage(id) =
                trigger.subject
            {
                catalog
                    .registries
                    .subtypes
                    .get(id)
                    .is_some_and(|entry| entry.external_id == "Ninja")
                    && trigger.object_filter == Some(vizier_content_magic::TargetPredicate::Player)
                    && trigger.controller_scope
                        == vizier_content_magic::TriggerControllerScope::SourceController
                    && trigger.observation_condition.is_none()
            } else {
                false
            }
        })
    }));
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert!(
        rendered
            .plain_text(&catalog)
            .unwrap()
            .contains("Whenever a Ninja you control deals combat damage to a player, draw a card.")
    );
}
