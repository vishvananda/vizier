//! A chosen source composes with the general damage effect: the choice is one
//! instruction, and the effect takes the chosen object as its source.

use crate::CardSource;
use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, Operation};

#[test]
fn damage_source_choice_and_effect_share_the_resolution_color_register() {
    use vizier_rules::{QueryKind, SelectorKind};

    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text, expected) in [
        (
            "Enchantment",
            "{1}, Pay 1 life: Prevent all damage that would be dealt to you this turn by a source of your choice that shares a color with the mana spent on this activation cost. (Colorless mana prevents no damage.)",
            QueryKind::ActivationManaColorMask,
        ),
        (
            "Artifact",
            "Imprint — When this artifact enters, you may exile target card from a graveyard.\n{2}, {T}: Prevent all damage that would be dealt this turn by a source of your choice that shares a color with the exiled card.",
            QueryKind::ObjectSetColorMask,
        ),
    ] {
        let source = crate::oracle_node::tests::probe_source(kind, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        let activation = card.abilities.last().unwrap();
        let operations = &activation.program.operations;
        let mut colors = None;
        let mut linked = None;
        let mut uses = Vec::new();
        for operation in operations {
            if let Operation::Select {
                selector: SelectorKind::ObjectsExiledWithObject,
                out,
                ..
            } = operation
            {
                linked = Some(*out);
            }
            if let Operation::Query { out, kind, inputs } = operation
                && *kind == expected
            {
                assert!(colors.replace(*out).is_none());
                assert_eq!(inputs.as_slice(), linked.as_slice());
            }
            if let Operation::ApplyAction { kind, inputs, .. } = operation {
                if *kind == ActionKind::ChooseDamageSource {
                    assert_eq!(Some(inputs[1]), colors);
                    uses.push(*kind);
                } else if *kind == ActionKind::CreateDamageEffect {
                    assert_eq!(Some(inputs[13]), colors);
                    uses.push(*kind);
                }
            }
        }
        assert_eq!(linked.is_some(), expected == QueryKind::ObjectSetColorMask);
        assert_eq!(
            uses,
            [
                ActionKind::ChooseDamageSource,
                ActionKind::CreateDamageEffect
            ]
        );
        let linked_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked_rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked_rules).unwrap();
    }
}

#[test]
fn chosen_damage_source_is_one_side_of_a_general_damage_effect() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Sacrifice this creature: The next time a source of your choice would deal damage to any target this turn, prevent that damage.",
        "Sacrifice this creature: Prevent all damage a red source of your choice would deal this turn.",
        "{T}: All damage that would be dealt to target creature this turn by a source of your choice is dealt to this creature instead.",
    ] {
        let source: CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f102",
            "name": "Source Probe",
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": "Creature — Cleric",
            "oracle_text": text,
            "keywords": [],
            "power": "1",
            "toughness": "1",
        }))
        .unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let actions: Vec<_> = card.abilities[0]
            .program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .filter(|kind| {
                matches!(
                    kind,
                    ActionKind::ChooseDamageSource | ActionKind::CreateDamageEffect
                )
            })
            .collect();
        assert_eq!(
            actions,
            [
                ActionKind::ChooseDamageSource,
                ActionKind::CreateDamageEffect
            ],
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// "This creature and/or you" is one locked object with the player beside it,
/// and "the next time" is one time for both.
#[test]
fn next_time_damage_to_an_object_and_its_controller_is_one_effect() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = crate::oracle_node::tests::probe_source(
        "Enchantment",
        "{5}{W}: The next time damage would be dealt to this enchantment and/or you this turn, that damage is dealt to any target instead.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageEffect,
                    ..
                }
            ))
    );
}

#[test]
fn described_recipients_compose_inside_one_mode() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f103",
        "name": "Mode Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Instant",
        "oracle_text": "Choose one —\n• Prevent all combat damage that would be dealt to you and creatures you control this turn.\n• You gain 3 life.",
        "keywords": [],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let creates = card.abilities[0].modes.iter().any(|mode| {
        mode.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageEffect,
                    ..
                }
            )
        })
    });
    assert!(creates, "{card:?}");
}

#[test]
fn a_chosen_source_shield_of_the_enchanted_creature_is_a_general_effect() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f104",
        "name": "Aura Probe",
        "layout": "normal",
        "mana_cost": "{W}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\n{1}: The next time a source of your choice would deal damage to enchanted creature this turn, prevent that damage.",
        "keywords": ["Enchant"],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let creates = card.abilities.iter().any(|ability| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageEffect,
                    ..
                }
            )
        })
    });
    assert!(creates, "{card:?}");
}

/// The stored effect names the program of its mode, so it can hold a set
/// that is read when damage would be dealt (rule 615.1).
#[test]
fn a_mode_holds_a_described_source_set() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f104",
        "name": "Mode Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Instant",
        "oracle_text": "Choose one —\n• Prevent all damage that would be dealt to white creatures this turn.\n• Draw a card.",
        "keywords": [],
    }))
    .unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    assert!(card.is_ok(), "{card:?}");
}

/// A description of spells is read from the source alone, so it stands for a
/// spell only where no permanent can match it.
#[test]
fn only_instants_and_sorceries_are_described_spell_sources() {
    use oracle_ir_grammar::model::ir;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let instant = ir::ObjectFilter::CardType(CardType::Instant);
    let sorcery = ir::ObjectFilter::CardType(CardType::Sorcery);
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let yours =
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let either = ir::ObjectFilter::AnyOf(vec![instant.clone(), sorcery]);
    assert!(super::names_instants_or_sorceries(&either));
    assert!(super::names_instants_or_sorceries(
        &ir::ObjectFilter::AllOf(vec![instant.clone(), yours.clone()])
    ));
    assert!(!super::names_instants_or_sorceries(&yours));
    assert!(!super::names_instants_or_sorceries(
        &ir::ObjectFilter::AnyOf(vec![instant, creature])
    ));
}
