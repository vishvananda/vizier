use vizier_rules::{Operation, ProgramKind, ProposalKind};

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
    let compiled = crate::compiler::compile_oracle_fixture(
        source,
        &crate::default_ruleset().expect("ruleset"),
    )
    .expect("transform combat draw");
    assert!(compiled.abilities.iter().any(|ability| {
        ability.face_index == 1
            && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::Damage
                    && trigger.subject == crate::TriggerSubject::SourceCombatDamage
                    && trigger.object_filter == Some(crate::TargetSpecPredicate::Player)
            })
    }));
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
        let compiled =
            crate::compiler::compile_oracle_fixture(&source, &ruleset).expect("combat draw");
        let ability = &compiled.abilities[0];
        assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
        let controller = vizier_content_magic::trigger_controller_parameter(&ability.program)
            .expect("captured trigger controller");
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::Draw, inputs }
                if inputs.first() == Some(&controller)
                    && ability.program.operations.iter().any(|value| matches!(value,
                        Operation::ConstInt { out, value: 1 } if inputs.get(1) == Some(out)))
        )));
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    }
}

#[test]
fn ingenious_infiltrator_interns_its_combat_damage_source_subtype() {
    let source = include_str!("../../../../fixtures/cards/ingenious-infiltrator-exact.jsonl");
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("exact Ingenious source");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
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
