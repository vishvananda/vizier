//! Printed trigger and target contracts that span a whole declaration.
use super::CompilePath;
use crate::gather::Gather as _;

fn compile(set: &str, id: &str) -> crate::CompiledCard {
    let source = set.lines().find(|row| row.contains(id)).unwrap();
    crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).unwrap()
}

const DARK: &str = include_str!("../../../../fixtures/cards/sets/DRK/candidates.jsonl");

#[test]
fn control_and_granted_ability_have_distinct_sources() {
    for (set, id, chooser) in [
        (
            include_str!("../../../../fixtures/cards/sets/CMM/candidates.jsonl"),
            "1e9053b5-5cca-486c-9dd8-b198a7b666bf",
            crate::TargetChooser::AbilityController,
        ),
        (
            include_str!("../../../../fixtures/cards/sets/M3C/candidates.jsonl"),
            "8f48c43e-fa70-4c4f-bb88-be0526303453",
            crate::TargetChooser::AbilityControllerForEachOpponent,
        ),
    ] {
        let node = compile(set, id);
        let cast = |a: &&crate::CompiledAbility| {
            a.spec
                .trigger
                .as_ref()
                .is_some_and(|t| t.event == crate::TriggerEventKind::SpellCast)
        };
        let printed = node.abilities.iter().find(cast).unwrap();
        assert_eq!(printed.spec.active_zones, [crate::AbilityZone::Stack]);
        assert_eq!(printed.spec.targets[0].chooser, chooser);
        let companion = node.abilities.iter().find(|a| !a.intrinsic).unwrap();
        let granted = crate::compiler_ability_grant::independent_contribution(companion.ordinal);
        assert_eq!(companion.ordinal, u32::MAX - printed.ordinal);
        assert!(printed.continuous_programs.contains(&granted));
    }
}

#[test]
fn cast_cost_and_upkeep_bind_different_players() {
    let node = compile(DARK, "98b88734-09e2-4209-a787-9b5b345391f9");
    for (index, controller) in [
        crate::TriggerPlayer::AbilityController,
        crate::TriggerPlayer::ActivePlayer,
    ]
    .into_iter()
    .enumerate()
    {
        let ability = &node.abilities[index];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.resolution_sacrifice.as_ref().unwrap().controller,
            controller
        );
    }
}

/// Every operation of a program, with those of its branches.
fn nested(operations: &[vizier_rules::Operation]) -> Vec<&vizier_rules::Operation> {
    operations
        .iter()
        .flat_map(|operation| {
            std::iter::once(operation).chain(
                vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .flat_map(nested),
            )
        })
        .gather()
}

#[test]
fn optional_hand_choice_permits_zero_or_one_card() {
    for (set, id) in [
        (
            include_str!("../../../../fixtures/cards/sets/HML/candidates.jsonl"),
            "e9a2cb10-6526-4a5c-bda7-e2f328b377dc",
        ),
        (DARK, "ddd053ea-5b91-4def-a003-2e297a170d99"),
        (DARK, "912c99a0-ee97-4bb9-8ab7-2e469d74fa03"),
    ] {
        let node = compile(set, id);
        let ability = &node.abilities[0];
        let activation = ability.spec.activation.as_ref().unwrap();
        if let Some(choice) = activation.resolution_object_choice.as_deref() {
            assert_eq!((choice.minimum, choice.maximum), (0, 1));
            continue;
        }
        let operations = nested(&ability.program.operations);
        let inputs = operations
            .iter()
            .find_map(|operation| {
                let vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ObjectSelection,
                    inputs,
                    ..
                } = operation
                else {
                    return None;
                };
                Some(inputs)
            })
            .unwrap_or_else(|| panic!("{operations:?}"));
        // The program asks yes or no first. The third operand of the choice is
        // its number of cards.
        assert!(operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Choose {
                kind: vizier_rules::DecisionKind::Boolean,
                ..
            }
        )));
        assert!(operations.iter().any(|operation| matches!(operation,
            vizier_rules::Operation::ConstInt { out, value: 1 } if *out == inputs[2])));
    }
}

#[test]
fn land_animation_renders_its_own_subtype() {
    const BOK: &str = include_str!("../../../../fixtures/cards/sets/BOK/candidates.jsonl");
    for id in [
        "5cd35d18-115b-4d7c-8d05-3d4c8303f46e",
        "f6c9c0e6-b851-4ede-8d7a-190c7cfd9051",
    ] {
        let node = compile(BOK, id);
        let source = BOK.lines().find(|s| s.contains(id)).unwrap();
        let evidence = crate::draft_evidence(&[node]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let catalog = crate::load_cardpack(&bytes).unwrap().catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        let data: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            data["oracle_text"].as_str().unwrap()
        );
    }
}

#[test]
fn magecraft_cast_and_copy_share_the_printed_trigger() {
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id": "8305d576-21d8-4ce7-8eda-a7cd9793aca5",
        "name": "Archmage Emeritus", "layout": "normal", "mana_cost": "{2}{U}{U}",
        "type_line": "Creature — Human Wizard", "power": "2", "toughness": "2",
        "oracle_text": "Magecraft — Whenever you cast or copy an instant or sorcery spell, draw a card."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let trigger = node.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.additional_events,
        [crate::TriggerEventKind::SpellCopied]
    );
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(
        matches!(&trigger.object_filter, Some(crate::TargetSpecPredicate::SpellCardTypes(types)) if types.as_slice() == ["Instant".to_owned(), "Sorcery".to_owned()])
    );
    assert!(!node.abilities[0].program.operations.is_empty());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
