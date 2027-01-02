//! One-card land subtype unions preserve search and activation contracts.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

#[test]
fn optional_attached_combat_basic_search_uses_deployed_continuation() {
    let mut source = super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant creature\nWhenever enchanted creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
    );
    source.keywords = vec!["Enchant".into()];
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.kind == crate::AbilityKind::Triggered)
        .unwrap();
    assert_eq!(
        vizier_content_magic::optional_basic_land_search::tapped(&ability.program),
        Some(true)
    );
    assert!(ability.uses_attached_object);
    assert_eq!(
        ability.spec.trigger.as_ref().unwrap().subject,
        crate::TriggerSubject::AttachedCombatDamageRecipient
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_basic_search_rejects_other_library_and_selection() {
    use oracle_ir_grammar::model::ir;
    let body: ir::Program = serde_json::from_value(serde_json::json!({"instructions": [
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{
            "searcher":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},"top":null,
            "choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},
                "filter":{"kind":"AllOf","args":[{"kind":"Supertype","args":"Basic"},{"kind":"CardType","args":"Land"}]}}],
            "also":[],"either":false,"outside":false}}}},
        {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Selected","args":0},"destination":{"Battlefield":{"controller":{"Player":{"kind":"AbilityController"}},"arrival":{"controller":null,"counters":[],"states":[],"tapped":true}}},"qualifiers":[]}}}},
        {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"excluding":null}}}}
    ]})).unwrap();
    let instruction = ir::Instruction::Optional {
        decider: ir::PlayerRef::AbilityController,
        body: body.clone(),
    };
    let mut valid_scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Triggered,
        subject_role: super::event_subject::Role::AttachedCombatDealer,
        ..Default::default()
    };
    super::search::lower_optional(
        &mut super::context::Lowering::default(),
        &mut valid_scope,
        &instruction,
        &body,
    )
    .unwrap();
    for change_owner in [true, false] {
        let mut bad = body.clone();
        if change_owner {
            if let ir::Instruction::Effect {
                operation: ir::Operation::Search { library_owner, .. },
                ..
            } = &mut bad.instructions[0]
            {
                *library_owner = ir::PlayerRef::Active;
            } else {
                panic!("search expected");
            }
        } else if let ir::Instruction::Effect {
            operation: ir::Operation::Move { objects, .. },
            ..
        } = &mut bad.instructions[1]
        {
            *objects = ir::ObjectSet::Selected(ir::ResultId(7));
        } else {
            panic!("move expected");
        }
        let instruction = ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body: bad.clone(),
        };
        let mut scope = super::bindings::Scope {
            resolution: super::bindings::Resolution::Triggered,
            subject_role: super::event_subject::Role::AttachedCombatDealer,
            ..Default::default()
        };
        assert!(
            super::search::lower_optional(
                &mut super::context::Lowering::default(),
                &mut scope,
                &instruction,
                &bad
            )
            .is_err()
        );
    }
}

fn source(text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000fa01", "name": "Search Land",
        "layout": "normal", "type_line": "Land", "oracle_text": text, "keywords": []
    }))
    .unwrap()
}

#[test]
fn land_subtype_disjunction_binds_single_search_and_cost() {
    let ruleset = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "{T}, Sacrifice this land: Search your library for a Mountain or Forest card, put it onto the battlefield, then shuffle.",
        "{T}, Pay 1 life, Sacrifice this land: Search your library for a Forest or Island card, put it onto the battlefield, then shuffle.",
        "{T}, Pay 1 life, Sacrifice this land: Search your library for a Plains or Island card, put it onto the battlefield, then shuffle.",
    ] {
        let card = source(text);
        let (path, node) = grammar.compile_with_path(&card, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let node = node.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BindLibrarySelection,
                item_bound: 1,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                ..
            }
        )));
    }
}

/// A cost that chooses an object keeps the search an instruction, which
/// selects its card after the costs are paid (rules 602.2b and 701.23a).
#[test]
fn a_search_follows_an_object_cost_and_keeps_its_cards() {
    use vizier_rules::{ActionKind, Operation, ProposalKind, SelectorKind};
    fn flattened(operations: &[Operation]) -> Vec<&Operation> {
        let mut found = Vec::new();
        for operation in operations {
            found.push(operation);
            for block in vizier_rules::register_flow::blocks(operation) {
                found.extend(flattened(block));
            }
        }
        found
    }
    let text = "{T}, Sacrifice another creature: Search your library for a Forest or Island card, put it onto the battlefield, then shuffle.";
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source("Creature — Elf", text);
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.activation.as_ref().unwrap().taps_source);
    assert_eq!(
        ability.spec.additional_costs,
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::SacrificeAnotherPermanent(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
            )
        )]
    );
    let operations = flattened(&ability.program.operations);
    for subtype in ["Forest", "Island"] {
        assert!(
            operations.iter().any(|operation| matches!(operation,
                Operation::ConstSubtype { value, .. } if value == subtype)),
            "{subtype}: {operations:?}"
        );
    }
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::ObjectsInSetWithAnySubtype,
                ..
            }
        )),
        "{operations:?}"
    );
    let action = |wanted: ActionKind| {
        operations.iter().position(
            |operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted),
        )
    };
    let selected = action(ActionKind::BindLibrarySelection).expect("selection");
    let shuffled = action(ActionKind::ShuffleLibrary).expect("shuffle");
    assert!(selected < shuffled, "{operations:?}");
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )),
        "{operations:?}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn hand_search_preserves_alternative_permanent_subtypes() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let card = super::tests::probe_source(
        "Sorcery",
        "Search your library for an Aura or Equipment card, reveal it, put it into your hand, then shuffle.",
    );
    let (path, node) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let choice = node.abilities[0]
        .spec
        .resolution_object_choice
        .as_ref()
        .unwrap();
    assert!(
        matches!(&choice.predicate, crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
        zone: crate::AbilityZone::Library, subtypes,
    } if subtypes == &["Aura","Equipment"])
    );
}

#[test]
fn a_targeted_discard_reads_a_count_of_the_state_or_of_the_turn() {
    for text in [
        "At the beginning of your upkeep, target opponent discards a card for each Shrine you control.",
        "When this creature dies, target opponent discards a card for each Zubera that died this turn.",
    ] {
        let audit = super::tests::audit("Enchantment Creature — Zubera Shrine", text);
        assert!(
            audit.iter().all(|a| a.refusals.is_empty()),
            "{text}: {audit:?}"
        );
    }
}

#[test]
fn optional_entry_single_search_preserves_choice_and_destination() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (quality, destination, tapped) in [
        ("a Plains card", "onto the battlefield tapped", true),
        ("a Forest card", "onto the battlefield", false),
        ("a land card", "onto the battlefield tapped", true),
    ] {
        let text = format!(
            "When this creature enters, you may search your library for {quality}, put it {destination}, then shuffle."
        );
        let card = super::tests::probe_source("Creature — Human", &text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            super::tests::audit("Creature — Human", &text)
        );
        let node = node.unwrap();
        let choice = node.abilities[0]
            .spec
            .resolution_object_choice
            .as_ref()
            .unwrap();
        assert_eq!(
            choice.source_player,
            crate::TriggerPlayer::AbilityController
        );
        assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, 1, false)
        );
        if quality == "a land card" {
            assert!(
                matches!(&choice.predicate, crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library, card_types, required_supertypes, required_subtypes
            } if card_types == &[crate::PermanentType::Land] && required_supertypes.is_empty() && required_subtypes.is_empty())
            );
        } else {
            let expected = if quality == "a Plains card" {
                "Plains"
            } else {
                "Forest"
            };
            assert!(
                matches!(&choice.predicate, crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library, card_types, required_supertypes, required_subtypes
            } if card_types.is_empty() && required_supertypes.is_empty() && required_subtypes == &[expected.to_owned()])
            );
        }
        let program = format!("{:?}", node.abilities[0].program);
        assert!(program.contains("ShuffleLibrary"), "{program}");
        assert!(program.contains("ZoneMove"), "{program}");
        if tapped {
            assert!(program.contains("value: true"), "{program}");
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        assert!(
            catalog.abilities[0]
                .traits
                .contains(&crate::AbilityTrait::OptionalResolution)
        );
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_entry_top_search_preserves_union_and_private_choice() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "When this creature enters, you may search your library for a Treefolk or Forest card, reveal it, then shuffle and put that card on top.";
    let card = super::tests::probe_source("Creature — Treefolk", text);
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Creature — Treefolk", text)
    );
    let node = node.unwrap();
    let choice = node.abilities[0]
        .spec
        .resolution_object_choice
        .as_ref()
        .unwrap();
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, false)
    );
    assert!(
        matches!(&choice.predicate, crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { zone: crate::AbilityZone::Library, subtypes } if subtypes.contains(&"Forest".to_owned()) && subtypes.contains(&"Treefolk".to_owned()))
    );
    let program = format!("{:?}", node.abilities[0].program);
    assert!(
        program.contains("Reveal")
            && program.contains("ShuffleLibrary")
            && program.contains("ReorderLibraryObjects"),
        "{program}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_entry_search_rejects_foreign_players_and_preserves_counts() {
    use oracle_ir_grammar::model::ir;
    use serde_json::json;

    let base = json!({"kind":"Triggered","args":{
        "announcement":{"modes":null,"targets":[]},
        "event":{"ZoneChange":{"from":null,"objects":{"kind":"SameObject","args":{"kind":"Source"}},"to":"Battlefield"}},
        "intervening_if":null, "limits":{"per_turn":null,"total":null},
        "body":{"instructions":[{"kind":"Optional","args":{
            "decider":{"kind":"AbilityController"},"body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{
                    "also":[],"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},
                        "filter":{"kind":"CardType","args":"Creature"}}],
                    "either":false,"library_owner":{"kind":"AbilityController"},"outside":false,
                    "searcher":{"kind":"AbilityController"},"top":null
                }}}},
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
                    "destination":{"OwnersGraveyard":{"counters":[],"states":[]}},
                    "objects":{"kind":"Selected","args":0},"qualifiers":[]
                }}}},
                {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{
                    "excluding":null,"players":{"kind":"One","args":{"kind":"AbilityController"}}
                }}}}
            ]}
        }}]}
    }});
    for edit in 0..5 {
        let mut value = base.clone();
        let search = &mut value["args"]["body"]["instructions"][0]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"];
        match edit {
            0 => {}
            1 => search["library_owner"]["kind"] = json!("Active"),
            2 => search["searcher"]["kind"] = json!("Active"),
            3 => search["choices"][0]["count"] = json!("AnyNumber"),
            4 => search["choices"][0]["count"]["UpTo"]["args"] = json!(2),
            _ => unreachable!(),
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let result =
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability);
        if matches!(edit, 1 | 2) {
            assert!(result.is_err(), "foreign player accepted for edit {edit}");
            continue;
        }
        let Ok(super::frame::NodeAbility::Triggered(triggered)) = result else {
            panic!("expected optional search for edit {edit}");
        };
        let maximum = match edit {
            0 => 1,
            3 => vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            4 => 2,
            _ => unreachable!(),
        };
        assert!(
            triggered
                .body
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind:vizier_rules::ActionKind::BindLibrarySelection,
                        item_bound, ..
                    } if *item_bound == maximum
                )),
            "edit {edit}: {:?}",
            triggered.body.program
        );
    }
}

#[test]
fn optional_entry_hand_search_keeps_alternative_subtypes_and_reveal() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "When this creature enters, you may search your library for an Equipment or Vehicle card, reveal it, put it into your hand, then shuffle.";
    let card = super::tests::probe_source("Creature — Human", text);
    let (path, node) = compiler.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit("Creature — Human", text)
    );
    let node = node.unwrap();
    let choice = node.abilities[0]
        .spec
        .resolution_object_choice
        .as_ref()
        .unwrap();
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, false)
    );
    assert!(
        matches!(&choice.predicate, crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { zone: crate::AbilityZone::Library, subtypes } if subtypes.contains(&"Equipment".to_owned()) && subtypes.contains(&"Vehicle".to_owned()))
    );
    let program = format!("{:?}", node.abilities[0].program);
    assert!(
        program.contains("Reveal")
            && program.contains("Hand")
            && program.contains("ShuffleLibrary"),
        "{program}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn search_reveal_shuffle_top_uses_bound_selection_in_normal_compilation() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (kind, text, maximum) in [
        (
            "Instant",
            "Search your library for a creature card, reveal it, then shuffle and put that card on top.",
            1,
        ),
        (
            "Instant",
            "Search your library for an artifact or enchantment card, reveal it, then shuffle and put that card on top.",
            1,
        ),
        (
            "Instant",
            "Search your library for up to three creature cards, reveal them, then shuffle and put those cards on top in any order.",
            3,
        ),
        (
            "Sorcery",
            "Search your library for any number of basic land cards, reveal those cards, then shuffle and put them on top.",
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ),
        (
            "Creature — Goblin",
            "When this creature enters, search your library for any number of Goblin cards, reveal them, then shuffle and put those cards on top in any order.",
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ),
    ] {
        let card = super::tests::probe_source(kind, text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            super::tests::audit(kind, text)
        );
        let node = node.unwrap();
        let choice = node.abilities[0]
            .spec
            .resolution_object_choice
            .as_ref()
            .unwrap();
        assert_eq!(
            (choice.minimum, choice.maximum, choice.reveal),
            (0, maximum, false),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(
            vizier_content_magic::bound_library_choice::choice(ability, program).is_some(),
            "runtime must recognize the library selection: {text}"
        );
    }
}

#[test]
fn search_top_refuses_mismatched_selection_and_operands() {
    use oracle_ir_grammar::model::ir;
    use serde_json::json;
    let base = json!({"kind":"Spell","args":{
        "announcement":{"modes":null,"targets":[]}, "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{
                "also":[],"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},"filter":{"kind":"CardType","args":"Creature"}}],
                "either":false,"library_owner":{"kind":"AbilityController"},"outside":false,"searcher":{"kind":"AbilityController"},"top":null
            }}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Reveal","args":{"objects":{"kind":"Selected","args":0}}}}},
            {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"excluding":{"kind":"Selected","args":0},"players":{"kind":"One","args":{"kind":"AbilityController"}}}}}},
            {"kind":"Effect","args":{"result":u32::MAX-2,"operation":{"kind":"ReorderLibrary","args":{"chooser":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},"objects":{"kind":"Selected","args":0},"end":"Top","order":"Chosen"}}}}
        ]}
    }});
    for edit in 0..9 {
        let mut value = base.clone();
        let instructions = &mut value["args"]["body"]["instructions"];
        if edit == 1 {
            instructions[1]["args"]["operation"]["args"]["objects"]["args"] = json!(1);
        }
        if edit == 2 {
            instructions[2]["args"]["operation"]["args"]["excluding"]["args"] = json!(1);
        }
        if edit == 3 {
            instructions[3]["args"]["operation"]["args"]["objects"]["args"] = json!(1);
        }
        if edit == 4 {
            instructions[2]["args"]["operation"]["args"]["excluding"] = json!(null);
        }
        if edit == 5 {
            instructions[3]["args"]["operation"]["args"]["end"] = json!("Bottom");
        }
        if edit == 6 {
            instructions[3]["args"]["operation"]["args"]["chooser"]["kind"] = json!("Active");
        }
        if edit == 7 {
            instructions[0]["args"]["operation"]["args"]["library_owner"]["kind"] = json!("Active");
        }
        if edit == 8 {
            instructions[0]["args"]["operation"]["args"]["choices"][0]["count"] =
                json!({"AsManyAsCan":{"kind":"Constant","args":1}});
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let lowered =
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability);
        // The general search owner takes another player's library. The
        // placement then takes only cards of the library that it names.
        // The general owners read the end of the library as written. One
        // card has one order, whoever is named to choose it, and a search
        // for a quality can find nothing (rule 701.23b).
        assert_eq!(
            lowered.is_ok(),
            matches!(edit, 0 | 5 | 6 | 7 | 8),
            "edit {edit}"
        );
    }
}

#[test]
fn activated_single_search_reveal_shuffle_top_is_a_bound_program() {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let text = "{1}, Sacrifice this enchantment: Search your library for an enchantment card, reveal it, then shuffle and put that card on top.";
    let source = super::tests::probe_source("Enchantment", text);
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.resolution_object_choice.is_none());
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    let ops = &program.operations;
    let selection = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::BindLibrarySelection,
                    ..
                }
            )
        })
        .unwrap();
    let reveal = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        })
        .unwrap();
    let shuffle = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    ..
                }
            )
        })
        .unwrap();
    let reorder = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderLibraryObjects,
                    ..
                }
            )
        })
        .unwrap();
    assert!(selection < reveal && reveal < shuffle && shuffle < reorder);
    if let Operation::ApplyAction {
        inputs: shuffle_inputs,
        item_bound: 1,
        ..
    } = &ops[shuffle]
    {
        if let Operation::ApplyAction {
            inputs: reorder_inputs,
            item_bound: 1,
            ..
        } = &ops[reorder]
        {
            assert_eq!(shuffle_inputs.len(), 2);
            assert_eq!(shuffle_inputs[0], reorder_inputs[0]);
            assert_eq!(shuffle_inputs[1], reorder_inputs[1]);
        } else {
            panic!("single-card reorder expected");
        }
    } else {
        panic!("single-card shuffle expected");
    }
}

#[test]
fn activated_search_top_takes_only_the_results_that_it_names() {
    use oracle_ir_grammar::model::ir;
    use serde_json::json;
    let base = json!({"kind":"Activated","args":{
        "announcement":{"modes":null,"targets":[]},
        "cost":{"parts":[{"Mana":[{"Generic":1}]},{"Sacrifice":{"choose":null,"objects":{"kind":"One","args":{"kind":"Source"}}}}]},
        "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},"origin":"Ordinary",
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{"also":[],"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},"filter":{"kind":"CardType","args":"Enchantment"}}],"either":false,"library_owner":{"kind":"AbilityController"},"outside":false,"searcher":{"kind":"AbilityController"},"top":null}}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Reveal","args":{"objects":{"kind":"Selected","args":0}}}}},
            {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"excluding":{"kind":"Selected","args":0},"players":{"kind":"One","args":{"kind":"AbilityController"}}}}}},
            {"kind":"Effect","args":{"result":u32::MAX-2,"operation":{"kind":"ReorderLibrary","args":{"chooser":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},"objects":{"kind":"Selected","args":0},"end":"Top","order":"Chosen"}}}}
        ]}
    }});
    for edit in 0..7 {
        let mut value = base.clone();
        let instructions = &mut value["args"]["body"]["instructions"];
        if edit == 1 {
            instructions[1]["args"]["operation"]["args"]["objects"]["args"] = json!(1);
        }
        if edit == 2 {
            instructions[2]["args"]["operation"]["args"]["excluding"]["args"] = json!(1);
        }
        if edit == 3 {
            instructions[3]["args"]["operation"]["args"]["objects"]["args"] = json!(1);
        }
        if edit == 4 {
            instructions.as_array_mut().unwrap().remove(2);
        }
        if edit == 5 {
            instructions[0]["args"]["operation"]["args"]["library_owner"]["kind"] = json!("Active");
        }
        if edit == 6 {
            instructions[3]["args"]["operation"]["args"]["chooser"]["kind"] = json!("Active");
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let result =
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability);
        // As above, the placement takes only cards of the library it names.
        // Without a shuffle the found card moves in the searched library, and
        // one card has one order.
        assert_eq!(
            result.is_ok(),
            matches!(edit, 0 | 4 | 5 | 6),
            "edit {edit}: {result:?}"
        );
    }
}

#[test]
fn activated_search_keeps_announced_x_for_mana_value() {
    let source = super::tests::probe_source(
        "Artifact",
        "{X}, {T}: Search your library for a creature card with mana value X or less, reveal it, put it into your hand, then shuffle.",
    );
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(
        program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::BindLibrarySelection,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn activated_bounded_search_binds_count_and_rejects_wrong_result() {
    use oracle_ir_grammar::model::ir;
    use serde_json::json;

    let base = json!({"kind":"Activated","args":{
        "announcement":{"modes":null,"targets":[]},
        "cost":{"parts":[{"Mana":[{"Generic":1}]}]},
        "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},"origin":"Ordinary",
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{"also":[],"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":3}},"filter":{"kind":"CardType","args":"Creature"}}],"either":false,"library_owner":{"kind":"AbilityController"},"outside":false,"searcher":{"kind":"AbilityController"},"top":null}}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Reveal","args":{"objects":{"kind":"Selected","args":0}}}}},
            {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Move","args":{"destination":{"OwnersHand":{"counters":[],"states":[]}},"objects":{"kind":"Selected","args":0},"qualifiers":[]}}}},
            {"kind":"Effect","args":{"result":u32::MAX-2,"operation":{"kind":"Shuffle","args":{"excluding":null,"players":{"kind":"One","args":{"kind":"AbilityController"}}}}}}
        ]}
    }});
    let ability: ir::Ability = serde_json::from_value(base.clone()).unwrap();
    let result =
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).unwrap();
    let super::frame::NodeAbility::Activated(activated) = result else {
        panic!("activated ability expected");
    };
    let choice = activated
        .body
        .object_choice
        .as_ref()
        .expect("preselected creature cards");
    assert_eq!((choice.minimum, choice.maximum), (0, 3));
    assert!(
        activated
            .body
            .program
            .parameters
            .iter()
            .any(|p| p.value_type == vizier_rules::ValueType::ObjectSet)
    );
    let mut invalid = base;
    invalid["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["objects"]["args"] =
        json!(1);
    let invalid: ir::Ability = serde_json::from_value(invalid).unwrap();
    assert!(
        super::frame::lower_ability(&mut super::context::Lowering::default(), &invalid).is_err()
    );
}

#[test]
fn repeated_basic_search_keeps_the_resumable_mode_action() {
    use vizier_rules::{ActionKind, Operation};
    let source = super::tests::probe_source(
        "Instant",
        "Choose three. You may choose the same mode more than once.\n• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\n• You gain 2 life.",
    );
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        catalog
            .programs
            .iter()
            .any(|p| p.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SearchBasicLandToBattlefield,
                    ..
                }
            )))
    );
}

#[test]
fn prowl_target_library_search_binds_selection_and_shuffle() {
    use vizier_rules::{ActionKind, Operation};
    let mut source = super::tests::probe_source(
        "Creature — Goblin Rogue",
        "Prowl {2}{B}\nWhen this creature enters, if its prowl cost was paid, search target opponent's library for three cards and exile them. Then that player shuffles.",
    );
    source.keywords = vec!["Prowl".into()];
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.intervening_condition == Some(crate::TriggerConditionSpec::SourceProwlPaid)
            })
        })
        .unwrap();
    let operations = &ability.program.operations;
    assert!(operations.iter().any(|op| matches!(op,Operation::ApplyAction {
        kind:ActionKind::SearchRegion,inputs,continuation_slot:Some(0),..
    } if inputs.len()==5 && operations.iter().any(|op|matches!(op, Operation::ConstInt {out,value:3} if *out==inputs[4])))));
    let owner = operations
        .iter()
        .find_map(|op| {
            if let Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Library,
                owner: Some(owner),
                ..
            } = op
            {
                Some(*owner)
            } else {
                None
            }
        })
        .unwrap();
    assert!(operations.iter().any(|op| matches!(op, Operation::Query {
        out, kind: vizier_rules::QueryKind::TargetController, ..
    } if *out == owner)));
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::ApplyAction {
        kind: ActionKind::ShuffleLibrary, inputs, ..
    } if inputs.as_slice() == [owner]))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn targeted_search_rejects_different_shuffle_owner_or_selection() {
    use oracle_ir_grammar::model::ir;
    let template = serde_json::json!({"kind":"Triggered","args":{
        "event":{"ZoneChange":{"from":null,"objects":{"kind":"SameObject","args":{"kind":"Source"}},"to":"Battlefield"}},
        "intervening_if":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"State","args":{"CostPaid":"Prowl"}}}},
        "limits":{"per_turn":null,"total":null},
        "announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,"filter":{"kind":"Any"},"kind":"Player","players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},"slot":0}]},
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{"searcher":{"kind":"AbilityController"},"library_owner":{"kind":"Target","args":{"slot":0,"index":0}},"top":null,"choices":[{"constraints":[],"count":{"AsManyAsCan":{"kind":"Constant","args":3}},"filter":{"kind":"Any"}}],"also":[],"either":false,"outside":false}}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{"objects":{"kind":"Selected","args":0},"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"qualifiers":[]}}}},
            {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"players":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},"excluding":null}}}}
        ]}
    }});
    for edit in 0..3 {
        let mut value = template.clone();
        if edit == 1 {
            value["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["players"]["args"] =
                serde_json::json!({"kind":"AbilityController"});
        }
        if edit == 2 {
            value["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]["args"] =
                serde_json::json!(1);
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let lowered =
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability);
        assert_eq!(lowered.is_ok(), edit == 0, "edit {edit}");
    }
}

#[test]
fn optional_upkeep_search_binds_choice_and_live_condition() {
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let text = "At the beginning of your upkeep, if an opponent controls more lands than you, you may search your library for up to three basic land cards, reveal them, put them into your hand, then shuffle.";
    let source = super::tests::probe_source("Enchantment", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.trigger_optional);
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 3, true)
    );
    assert!(
        matches!(&choice.predicate, crate::TargetSpecPredicate::ZoneCards {
        zone: crate::AbilityZone::Library, card_types, required_supertypes, required_subtypes
    } if card_types.as_slice() == [crate::PermanentType::Land] && required_supertypes.len() == 1 && required_supertypes[0] == "Basic" && required_subtypes.is_empty())
    );
    assert_eq!(
        ability.spec.trigger.as_ref().unwrap().intervening_condition,
        Some(crate::TriggerConditionSpec::OpponentControlsMoreLands)
    );
    let condition = ability.condition_program.as_ref().unwrap();
    assert!(condition.operations.iter().any(|op| matches!(op, Operation::ForEach { operations, .. }
        if operations.iter().any(|op| matches!(op, Operation::Query { kind: QueryKind::PlayersAreOpponents, .. })))));
    let program = &ability.program;
    let (inputs, count) = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs,
                continuation_slot: Some(0),
                ..
            } = op
            {
                Some((inputs, inputs[4]))
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(inputs.len(), 5);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 3 } if *out == count))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    linked.verify(&card.abilities[0].program).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_search_consumers_require_the_same_selection_and_order() {
    use super::bindings::{Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"Search","args":{
        "searcher":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},
        "top":null,"also":[],"either":false,"outside":false,
        "choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":3}},
            "filter":{"kind":"AllOf","args":[{"kind":"Supertype","args":"Basic"},{"kind":"CardType","args":"Land"}]}}]
    }})).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        optional_resolution: true,
        ..Scope::default()
    };
    super::search::lower(
        &mut super::context::Lowering::default(),
        &mut scope,
        &ir::ResultId(4),
        &operation,
        &[],
    )
    .unwrap();
    let selected = ir::ObjectSet::Selected(ir::ResultId(4));
    let wrong = ir::ObjectSet::Selected(ir::ResultId(5));
    let destination: ir::MovementDestination =
        serde_json::from_value(serde_json::json!({"OwnersHand":{"counters":[],"states":[]}}))
            .unwrap();
    let players = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    assert!(!super::search::move_selection(
        &mut scope,
        &selected,
        &destination
    ));
    assert!(!super::search::reveal_selection(&mut scope, &wrong));
    assert!(super::search::reveal_selection(&mut scope, &selected));
    assert!(!super::search::reveal_selection(&mut scope, &selected));
    assert!(!super::search::move_selection(
        &mut scope,
        &wrong,
        &destination
    ));
    assert!(super::search::move_selection(
        &mut scope,
        &selected,
        &destination
    ));
    assert!(!super::search::finish_compound(
        &mut scope,
        &players,
        Some(&selected)
    ));
    assert!(super::search::finish_compound(&mut scope, &players, None));
    assert_eq!(
        scope.compound_search.as_ref().unwrap().step,
        super::bindings::SearchStep::Complete
    );
    assert!(scope.single_library_search);
}
