//! Replacement abilities lowered through nodes: a permanent's replacement
//! of its own entry (rules 614.1c and 614.12) and the damage prevention an
//! ability creates (rule 615).

use super::NodeCapability;
use crate::CardSource;
use crate::gather::Gather as _;

#[path = "replacement_library_selection_tests.rs"]
mod library_selection_tests;
#[test]
fn outside_game_draw_replacement_compiles_and_checks_operands() {
    use crate::oracle_node::{
        CompilePath,
        bindings::{Extent, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    let source = probe(
        "Artifact",
        "{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand.",
    );
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(
        crate::decode_created_replacement(&card.abilities[0].program),
        Some(crate::CreatedReplacement::OutsideGameCardDraw)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[0].programs.resolution.unwrap())
        .unwrap();
    assert_eq!(
        crate::decode_created_replacement(program),
        Some(crate::CreatedReplacement::OutsideGameCardDraw)
    );

    let original = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Player":{"event":"Draw","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
        "duration":"EndOfTurn","limit":"NextOccurrence",
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}}}},
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"Wish","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"filter":{"kind":"Any"},"reveal":false}}}}
        ]}
    }});
    for edit in 0..5 {
        let mut input = original.clone();
        if edit == 1 {
            input["args"]["limit"] = "UntilExpired".into();
        }
        if edit == 2 {
            input["args"]["event"]["Player"]["players"] = serde_json::json!({"kind":"All"});
        }
        if edit == 3 {
            input["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["reveal"] =
                true.into();
        }
        if edit == 4 {
            input["args"]["body"]["instructions"]
                .as_array_mut()
                .unwrap()
                .remove(0);
        }
        let operation: ir::Operation = serde_json::from_value(input).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!("replacement");
        };
        let mut scope = Scope {
            created_replacement_frame: Some(true),
            final_step: true,
            extent: Extent::Whole,
            ..Scope::default()
        };
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        // A revealed card is the one step of an event body.
        assert_eq!(result.is_ok(), matches!(edit, 0 | 3), "edit {edit}");
    }
}

#[test]
fn conditional_entry_counters_preserve_guards_and_catalog_metadata() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{CounterKind, ManaColor, StaticOperation, decode_static_operation};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let cases = [
        (
            "Revolt — This creature enters with two +1/+1 counters on it if a permanent left the battlefield under your control this turn.",
            StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn {
                counter: CounterKind::PlusOnePlusOne,
                count: 2,
            },
        ),
        (
            "Disappear — This creature enters with a +1/+1 counter on it if a permanent left the battlefield under your control this turn.",
            StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
            },
        ),
        (
            "Ferocious — This creature enters with a +1/+1 counter on it if you control a creature with power 4 or greater.",
            StaticOperation::EntersWithCountersIfControllerCreaturePowerAtLeast {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                threshold: 4,
            },
        ),
        (
            "Adamant — If at least three white mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: Some(ManaColor::White),
                minimum: 3,
            },
        ),
        (
            "Adamant — If at least three blue mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: Some(ManaColor::Blue),
                minimum: 3,
            },
        ),
        (
            "Adamant — If at least three black mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: Some(ManaColor::Black),
                minimum: 3,
            },
        ),
        (
            "Adamant — If at least three red mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: Some(ManaColor::Red),
                minimum: 3,
            },
        ),
        (
            "Adamant — If at least three green mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: Some(ManaColor::Green),
                minimum: 3,
            },
        ),
        (
            "Adamant — If at least three mana of the same color was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
            StaticOperation::EntersWithManaSpentCounters {
                counter: CounterKind::PlusOnePlusOne,
                count: 1,
                color: None,
                minimum: 3,
            },
        ),
    ];
    for (text, expected) in cases {
        let source = probe("Creature — Bear", text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some(), "{text}");
        assert_eq!(
            decode_static_operation(&ability.program).unwrap(),
            expected,
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn conditional_entry_counter_rejects_changed_bindings_and_operands() {
    use oracle_ir_grammar::model::ir;
    let original = serde_json::json!({"kind":"Replacement","args":{
        "active":"SourceEntering", "event":{"Enter":{"objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
        "body":{"instructions":[{"kind":"If","args":{
            "condition":{"kind":"Compare","args":{"left":{"kind":"ManaSpent","args":{"object":{"kind":"Source"},"filter":{"colors":["Blue"],"snow":false},"aggregation":"Count"}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":3}}}}},
            "then":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"AddCounters":{"amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[1,1]}}}}},"result":u32::MAX}}]},
            "otherwise":{"instructions":[]}}}]}}});
    for edit in 0..4 {
        let mut value = original.clone();
        let instruction = &mut value["args"]["body"]["instructions"][0]["args"];
        match edit {
            0 => {
                instruction["condition"]["args"]["left"]["args"]["object"]["kind"] =
                    "EventSubject".into();
            }
            1 => instruction["condition"]["args"]["left"]["args"]["filter"]["snow"] = true.into(),
            2 => {
                instruction["condition"]["args"]["left"]["args"]["filter"]["colors"] =
                    serde_json::json!(["Blue", "Red"]);
            }
            3 => {
                let branch = instruction["then"].clone();
                instruction["otherwise"] = branch;
            }
            _ => unreachable!(),
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let lowered = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        // Counters of both branches are two parts, one with the condition and
        // one with its negation.
        assert_eq!(lowered.is_ok(), edit == 3, "edit {edit}");
    }
}

#[test]
fn conditional_entry_departure_checks_current_turn_and_subject_identity() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"SourceEntering", "event":{"Enter":{"objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
        "body":{"instructions":[{"kind":"If","args":{
            "condition":{"kind":"Compare","args":{"left":{"kind":"EventHistory","args":{"event":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"EventSubject"}}}}}},"measure":"Occurrences","window":"ThisTurn"}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}},
            "then":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"AddCounters":{"amount":{"kind":"Constant","args":2},"kind":{"PowerToughness":[1,1]}}}}},"result":u32::MAX}}]},
            "otherwise":{"instructions":[]}}}]}}});
    for edit in 0..6 {
        let mut value = base.clone();
        if edit == 5 {
            value["args"]["event"]["Enter"]["objects"]["args"]["kind"] = "EventSubject".into();
        }
        let instruction = &mut value["args"]["body"]["instructions"][0]["args"];
        let history = &mut instruction["condition"]["args"]["left"]["args"];
        match edit {
            0 | 5 => {}
            1 => history["window"] = "LastTurn".into(),
            2 => history["event"]["Object"]["event"] = "Attacks".into(),
            3 => {
                history["event"]["Object"]["objects"]["args"]["args"]["args"]["kind"] =
                    "Source".into();
            }
            4 => instruction["condition"]["args"]["test"]["args"]["value"]["args"] = 2.into(),
            _ => unreachable!(),
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        match edit {
            0 => assert!(matches!(result, Ok(super::NodeAbility::Replacement(_)))),
            // Another count of this turn is a condition program, which the
            // entry asks before the permanent moves (rule 614.12).
            2 | 4 => assert!(
                matches!(&result, Ok(super::NodeAbility::Group(group))
                    if group.parts.iter().all(|part| part.condition.is_some())),
                "edit {edit}"
            ),
            _ => assert!(result.is_err(), "edit {edit}"),
        }
    }
}

#[test]
fn counted_entry_counters_preserve_quantity_and_conditions() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{CounterKind, StaticOperation, decode_static_operation};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (index, text) in [
        "This creature enters with a +1/+1 counter on it for each creature that died this turn.",
        "This creature enters with a +1/+1 counter on it for each creature you control.",
        "Morbid — This creature enters with two +1/+1 counters on it if a creature died this turn.",
        "This creature enters with three +1/+1 counters on it if a creature died this turn.",
        "Morbid — This creature enters with a -1/-1 counter on it if a creature died this turn.",
    ]
    .into_iter()
    .enumerate()
    {
        let source = probe("Creature — Bear", text);
        let (path, node) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = node.unwrap();
        let operation = decode_static_operation(&node.abilities[0].program).unwrap();
        if index < 2 {
            assert!(
                matches!(
                    operation,
                    StaticOperation::EntersWithCountersByCount {
                        counter: CounterKind::PlusOnePlusOne,
                        ..
                    }
                ),
                "{text}"
            );
        } else {
            assert_eq!(
                operation,
                StaticOperation::EntersWithCountersIfCreatureDiedThisTurn {
                    counter: if index == 4 {
                        CounterKind::MinusOneMinusOne
                    } else {
                        CounterKind::PlusOnePlusOne
                    },
                    count: [2, 3, 1][index - 2],
                },
                "{text}"
            );
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

pub(super) fn probe(type_line: &str, text: &str) -> CardSource {
    let mut source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Replacement Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": text,
        "keywords": [],
    }))
    .expect("card source");
    if type_line.contains("Creature") {
        source.power = Some("1".to_owned());
        source.toughness = Some("1".to_owned());
    }
    source
}

#[test]
fn paid_prevention_retains_the_target_and_independent_permission() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000142", "name":"Guardian Angel",
        "layout":"normal", "mana_cost":"{X}{W}", "type_line":"Instant",
        "oracle_text":"Prevent the next X damage that would be dealt to any target this turn. Until end of turn, you may pay {1} any time you could cast an instant. If you do, prevent the next 1 damage that would be dealt to that permanent or player this turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let actions: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs,
                ..
            } = operation
            {
                Some(inputs)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0][0], actions[1][0]);
    assert!(program.parameters.contains(&actions[0][1]));
    for (register, expected) in [(actions[1][1], 0), (actions[1][2], 1), (actions[1][3], 1)] {
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == register && *value == expected)));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn player_gain_replacement_compiles_to_continuous_restriction() {
    use crate::oracle_node::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for amount in [1, 3] {
        let text =
            format!("If you would gain life, you gain that much life plus {amount} instead.");
        let source = probe("Creature — Bear", &text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some());
        assert_eq!(
            ability.spec.active_zones,
            vec![crate::AbilityZone::Battlefield]
        );
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(crate::StaticRestriction::IncreaseLifeGain { amount })
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn player_gain_replacement_refuses_other_events_and_provenance() {
    use oracle_ir_grammar::model::ir;
    let original = serde_json::json!({"kind":"Replacement","args":{
    "active":"Battlefield",
    "event":{"Player":{"event":"GainLife","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
    "body":{"instructions":[
        {"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":"Cancel"}},"result":u32::MAX}},
        {"kind":"Effect","args":{"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Add","args":[{"kind":"EventAmount"},{"kind":"Constant","args":1}]} }},"result":u32::MAX-1}}
    ]}}});
    let mut equivalent = original.clone();
    let args = &mut equivalent["args"]["body"]["instructions"][1]["args"]["operation"]["args"];
    args["players"]["args"]["kind"] = "EventSubject".into();
    args["amount"]["args"].as_array_mut().unwrap().swap(0, 1);
    let ability: ir::Ability = serde_json::from_value(equivalent).unwrap();
    assert!(
        super::replacement::lower_replacement(&mut super::context::Lowering::default(), &ability)
            .is_ok()
    );
    for mutation in 0..8 {
        let mut input = original.clone();
        let args = &mut input["args"];
        if mutation == 0 {
            args["event"]["Player"]["event"] = "Draw".into();
        }
        if mutation == 1 {
            args["event"]["Player"]["event"] = "GainLifeByEffect".into();
        }
        if mutation == 2 {
            args["event"]["Player"]["players"] = serde_json::json!({"kind":"All"});
        }
        if mutation == 3 {
            args["body"]["instructions"][1]["args"]["operation"]["args"]["players"]["args"]["kind"] =
                "Active".into();
        }
        if mutation == 4 {
            args["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"][0] =
                serde_json::json!({"kind":"Constant","args":1});
        }
        if mutation == 5 {
            args["body"]["instructions"][1]["args"]["operation"]["args"]["amount"]["args"][1]["args"] =
                (-1).into();
        }
        if mutation == 6 {
            args["body"]["instructions"]
                .as_array_mut()
                .unwrap()
                .remove(0);
        }
        if mutation == 7 {
            let extra = args["body"]["instructions"][1].clone();
            args["body"]["instructions"]
                .as_array_mut()
                .unwrap()
                .push(extra);
        }
        let ability: ir::Ability = serde_json::from_value(input).unwrap();
        assert!(
            super::replacement::lower_replacement(
                &mut super::context::Lowering::default(),
                &ability
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
    let ability: ir::Ability = serde_json::from_value(original).unwrap();
    let mut lowering = super::context::Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(super::replacement::lower_replacement(&mut lowering, &ability).is_err());
}

/// Entry replacements retain their typed operation and printed frame.
#[test]
fn entry_replacements_emit_typed_operations() {
    use vizier_content_magic::{
        CounterKind as C, EntryPermanentCountBound as B, EntryPermanentThreshold as T,
        EntryValueKind as V, PermanentType as P, StaticOperation as S,
    };
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (index, (type_line, text)) in [
        ("Land", "This land enters tapped."),
        ("Creature — Bear", "This creature enters tapped."),
        ("Artifact", "This artifact enters tapped."),
        (
            "Land",
            "This land enters tapped unless you control two or more other lands.",
        ),
        (
            "Land",
            "This land enters tapped unless you control two or fewer other lands.",
        ),
        (
            "Land",
            "This land enters tapped unless you control two or more basic lands.",
        ),
        (
            "Land",
            "This land enters tapped unless you control a basic land.",
        ),
        (
            "Land",
            "This land enters tapped unless you control a planeswalker.",
        ),
        (
            "Land",
            "This land enters tapped unless a player has 13 or less life.",
        ),
        (
            "Land",
            "This land enters tapped unless you have two or more opponents.",
        ),
        (
            "Creature — Bear",
            "This creature enters with two +1/+1 counters on it.",
        ),
        (
            "Creature — Bear",
            "This creature enters with a +1/+1 counter on it.",
        ),
        (
            "Creature — Bear",
            "This creature enters with two -1/-1 counters on it.",
        ),
        (
            "Creature — Bear",
            "This creature enters with X +1/+1 counters on it.",
        ),
        (
            "Artifact",
            "This artifact enters with three charge counters on it.",
        ),
        (
            "Creature — Bear",
            "As this creature enters, choose a color.",
        ),
        (
            "Creature — Bear",
            "As this creature enters, choose a creature type.",
        ),
        (
            "Enchantment",
            "As this enchantment enters, choose a creature type.",
        ),
        ("Artifact", "As this artifact enters, choose an opponent."),
    ]
    .into_iter()
    .enumerate()
    {
        let source = probe(type_line, text);
        let node = compiler.compile(&source, &ruleset).expect(text);
        let node = &node.abilities[0];
        assert_eq!(node.mechanic_id, "oracle.replacement", "{text}");
        assert!(node.display.is_some(), "{text}");
        assert_eq!(node.source, text, "{text}");
        let threshold = |card_type, basic_only, exclude_source, bound| {
            S::EntersTappedUnlessControlledPermanentThreshold(T {
                card_type,
                basic_only,
                exclude_source,
                bound,
            })
        };
        let expected = match index {
            0..=2 => S::EntersTapped,
            3 => threshold(P::Land, false, true, B::AtLeast(2)),
            4 => threshold(P::Land, false, true, B::AtMost(2)),
            5 => threshold(P::Land, true, false, B::AtLeast(2)),
            6 => threshold(P::Land, true, false, B::AtLeast(1)),
            7 => threshold(P::Planeswalker, false, false, B::AtLeast(1)),
            8 => S::EntersTappedUnlessAnyPlayerLifeAtMost { threshold: 13 },
            9 => S::EntersTappedUnlessOpponentsAtLeast { minimum: 2 },
            10 => S::EntersWithCounters {
                counter: C::PlusOnePlusOne,
                count: 2,
            },
            11 => S::EntersWithCounters {
                counter: C::PlusOnePlusOne,
                count: 1,
            },
            12 => S::EntersWithCounters {
                counter: C::MinusOneMinusOne,
                count: 2,
            },
            13 => S::EntersWithVariableCounters {
                counter: C::PlusOnePlusOne,
            },
            14 => S::EntersWithCounters {
                counter: C::Charge,
                count: 3,
            },
            15 => S::EntersChooseValues {
                choices: vec![V::Color],
            },
            16 | 17 => S::EntersChooseValues {
                choices: vec![V::CreatureType],
            },
            18 => S::EntersChooseValues {
                choices: vec![V::Opponent],
            },
            _ => unreachable!(),
        };
        assert_eq!(
            vizier_content_magic::decode_static_operation(&node.program),
            Ok(expected),
            "{text}"
        );
        assert_eq!(
            node.program.kind,
            vizier_rules::ProgramKind::Replacement,
            "{text}"
        );
    }
}

/// Prevention creates a bounded shield or prevents combat damage (rule 615.7).
#[test]
fn prevention_emits_typed_actions() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    for (index, (type_line, text, mechanic)) in [
        (
            "Instant",
            "Prevent all combat damage that would be dealt this turn.",
            "oracle.spell",
        ),
        (
            "Instant",
            "Prevent the next 3 damage that would be dealt to any target this turn.",
            "oracle.spell",
        ),
        (
            "Artifact",
            "{T}: Prevent the next 1 damage that would be dealt to any target this turn.",
            "oracle.activated",
        ),
        (
            "Artifact",
            "{T}, Sacrifice this artifact: Prevent all combat damage that would be dealt this turn.",
            "oracle.activated",
        ),
    ].into_iter().enumerate() {
        let source = probe(type_line, text);
        let node = compiler.compile(&source, &ruleset).expect(text);
        let node = &node.abilities[0];
        assert_eq!(node.mechanic_id, mechanic, "{text}");
        assert!(node.display.is_some(), "{text}");
        let kind = if index == 0 || index == 3 {
            vizier_rules::ActionKind::CreateCombatDamagePrevention
        } else {
            vizier_rules::ActionKind::CreatePreventionShield
        };
        let inputs = node.program.operations.iter().find_map(|op| {
            if let vizier_rules::Operation::ApplyAction { kind: actual, inputs, .. } = op {
                (*actual == kind).then_some(inputs)
            } else {
                None
            }
        }).expect("prevention action");
        assert_eq!(node.spec.targets.len(), usize::from(index == 1 || index == 2), "{text}");
        if index == 1 || index == 2 {
            let amount = if index == 1 { 3 } else { 1 };
            assert!(node.program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::ConstInt { out, value } if *out == inputs[1] && *value == amount)), "{text}");
            assert_eq!(inputs[0], node.program.parameters[0]);
        }
    }
}

#[test]
fn source_combat_and_recipient_shields_keep_their_bindings() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE, ValueType};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, action, parameter) in [
        (
            "Instant",
            "Prevent all combat damage that would be dealt by target attacking creature this turn.",
            ActionKind::CreateObjectCombatDamagePrevention,
            ValueType::Target,
        ),
        (
            "Creature — Human",
            "{W}{B}, {T}: Prevent all combat damage that would be dealt by target creature this turn.",
            ActionKind::CreateObjectCombatDamagePrevention,
            ValueType::Target,
        ),
        (
            "Artifact",
            "{3}, {T}: Prevent the next 2 damage that would be dealt to you this turn.",
            ActionKind::CreatePreventionShield,
            ValueType::Player,
        ),
        (
            "Creature — Human",
            "{1}: Prevent the next 1 damage that would be dealt to this creature this turn.",
            ActionKind::CreatePreventionShield,
            ValueType::Target,
        ),
    ] {
        let source = probe(type_line, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.program.parameters[0].value_type, parameter,
            "{text}"
        );
        assert!(ability.display.is_some(), "{text}");
        assert!(
            ability.program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind, .. } if *kind == action)),
            "{text}"
        );
        if action == ActionKind::CreateObjectCombatDamagePrevention {
            assert!(ability.program.operations.iter().any(|op| matches!(op,
                Operation::Capture { capture_tag, .. } if *capture_tag == SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE)));
            let [target] = ability.spec.targets.as_slice() else {
                panic!("one source target")
            };
            let expected = if type_line == "Instant" {
                "Destroy target attacking creature."
            } else {
                "Destroy target creature."
            };
            let (path, control) = compiler.compile_with_path(&probe("Instant", expected), &rules);
            assert_eq!(path, CompilePath::Node);
            assert_eq!(
                target.predicate,
                control.unwrap().abilities[0].spec.targets[0].predicate
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn prevention_shield_reads_announced_x() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, ValueType};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = probe(
        "Instant",
        "Prevent the next X damage that would be dealt to any target this turn.",
    );
    source.mana_cost = Some("{X}{W}".into());
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    let [target, x] = program.parameters.as_slice() else {
        panic!("{program:?}")
    };
    assert_eq!(target.value_type, ValueType::Target);
    assert_eq!(x.value_type, ValueType::Int);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::CreatePreventionShield, inputs, .. }
        if inputs == &vec![*target, *x])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let unbound = probe(
        "Instant",
        "Prevent the next X damage that would be dealt to any target this turn.",
    );
    let audits = compiler.audit_nodes(&unbound).unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability
                == NodeCapability::Engine("an X that this program does not hold"))
    );
}

#[test]
fn source_prevention_uses_its_slot_and_keeps_next_occurrence_apart() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ValueType};

    let mut json = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Combat",
            "recipients":"Any","source_kind":"Permanent",
            "sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":3,"index":0}}},
            "subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{
            "operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},
            "result":u32::MAX}}]}
    }});
    for accepted in [true, false] {
        if !accepted {
            json["args"]["limit"] = serde_json::json!("NextOccurrence");
        }
        let operation: ir::Operation = serde_json::from_value(json.clone()).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(3, 0, target, true);
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        // "The next time" is a general prevention effect with one use.
        assert!(result.is_ok());
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageEffect,
                    ..
                }
            )),
            !accepted
        );
        assert_eq!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateObjectCombatDamagePrevention, inputs, .. }
            if inputs == &vec![target])), accepted);
    }
}

/// The death replacement applies to the same creature as the damage.
#[test]
fn dying_creature_exile_preserves_damage_and_replacement() {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let text = "This spell deals 3 damage to target creature. If that creature would die this turn, exile it instead.";
    let card = compiler
        .compile(&probe("Sorcery", text), &ruleset)
        .expect(text);
    let ability = &card.abilities[0];
    assert_eq!(ability.mechanic_id, "oracle.spell");
    assert_eq!(ability.spec.targets.len(), 1);
    let operations = &ability.program.operations;
    let damage = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                }
            )
        })
        .unwrap();
    let exile = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDyingCreatureExileReplacement,
                    ..
                }
            )
        })
        .unwrap();
    assert!(damage < exile);
    let Operation::ProposeEvent {
        inputs: damage_inputs,
        ..
    } = &operations[damage]
    else {
        unreachable!()
    };
    let Operation::ApplyAction {
        inputs: exile_inputs,
        ..
    } = &operations[exile]
    else {
        unreachable!()
    };
    assert_eq!(damage_inputs[0], exile_inputs[0]);
    assert!(
        operations.iter().any(
            |op| matches!(op, Operation::ConstInt { out, value: 3 } if *out == damage_inputs[1])
        )
    );
    assert!(operations.iter().any(|op| matches!(op, Operation::ConstDuration { out, value: vizier_rules::DurationKind::UntilEndOfTurn } if *out == exile_inputs[1])));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// "If you control N or more other lands, this land enters tapped" is
/// "unless you control N - 1 or fewer".
#[test]
fn a_positive_condition_is_the_negated_exception() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let text = "If you control two or more other lands, this land enters tapped.";
    let node = compiler
        .compile(&probe("Land", text), &ruleset)
        .expect(text);
    let ability = &node.abilities[0];
    assert_eq!(ability.mechanic_id, "oracle.replacement");
    let threshold = vizier_content_magic::EntryPermanentThreshold {
        card_type: crate::PermanentType::Land,
        basic_only: false,
        exclude_source: true,
        bound: vizier_content_magic::EntryPermanentCountBound::AtMost(1),
    };
    assert_eq!(
        ability.program,
        vizier_content_magic::enters_tapped_unless_permanents_program(threshold)
    );
}

/// The condition of an entry reads the payment of the spell that enters.
#[test]
fn an_entry_condition_reads_the_mana_of_the_cast() {
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let text = "This creature enters with two +1/+1 counters on it if it wasn't cast or no mana \
                was spent to cast it.";
    let audits = compiler
        .audit_nodes(&probe("Creature — Bear", text))
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert!(!audits.is_empty());
    for audit in &audits {
        assert!(audit.refusals.is_empty(), "{:?}", audit.refusals);
    }
}

#[test]
fn prepared_entry_keeps_the_linked_replacement_program() {
    use crate::oracle_node::CompilePath;
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "03931270-504a-4b0b-af3f-918bf124ea07",
        "name": "Maelstrom Artisan // Rocket Volley", "layout": "prepare",
        "keywords": ["Haste", "Prepared"],
        "card_faces": [
            {"name":"Maelstrom Artisan", "mana_cost":"{1}{R}{R}", "type_line":"Creature — Minotaur Sorcerer", "power":"3", "toughness":"2", "oracle_text":"Haste\nThis creature enters prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)"},
            {"name":"Rocket Volley", "mana_cost":"{1}{R}", "type_line":"Sorcery", "oracle_text":"Destroy target nonbasic land."}
        ]
    })).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    let entry = node.abilities.iter().find(|a| a.face_index == 0 && a.program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::ApplyAction {kind: vizier_rules::ActionKind::PrepareObject, inputs, ..} if inputs.as_slice() == a.program.parameters.as_slice() && inputs.len() == 1))).expect("prepare the entering object");
    assert!(entry.intrinsic);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn initial_day_and_subsequent_changes_use_distinct_programs() {
    use crate::oracle_node::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = super::tests::probe_source(
        "Creature — Wizard",
        "If it's neither day nor night, it becomes day as this creature enters.\nWhenever day becomes night or night becomes day, draw a card.",
    );
    source.power = Some("2".into());
    source.toughness = Some("3".into());
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [entry, change] = card.abilities.as_slice() else {
        panic!("expected a replacement and a change trigger")
    };
    assert_eq!(entry.program, crate::compiler_day_entry::program());
    assert_eq!(
        change.spec.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::DayNightChanged
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn only_a_controller_day_action_can_initialize_the_game() {
    use oracle_ir_grammar::model::ir;
    let action = ir::KeywordAction::BecomeDay;
    assert!(super::keyword_action::initialize_day(&action, &ir::PlayerSet::All).is_none());
    assert!(
        super::keyword_action::initialize_day(
            &ir::KeywordAction::Learn,
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        )
        .is_none()
    );
}

/// The pool of one card type on the battlefield.
fn battlefield(kind: crate::PermanentType) -> vizier_content_magic::EntryCopyPool {
    vizier_content_magic::EntryCopyPool {
        zone: vizier_content_magic::EntryCopyZone::Battlefield,
        predicate: Some(vizier_rules::ObjectPredicate::CardTypes(kind.runtime_bit())),
        inputs: Vec::new(),
    }
}

#[test]
fn optional_entry_copy_emits_program_and_catalog_metadata() {
    use crate::PermanentType;
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::token_copy_program::CopyChange;
    use vizier_content_magic::{StaticOperation, decode_static_operation};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, target, added) in [
        (
            "Creature — Shapeshifter",
            "You may have this creature enter as a copy of any creature on the battlefield.",
            PermanentType::Creature,
            None,
        ),
        (
            "Artifact",
            "You may have this artifact enter as a copy of any artifact on the battlefield.",
            PermanentType::Artifact,
            None,
        ),
        (
            "Enchantment",
            "You may have this enchantment enter as a copy of any enchantment on the battlefield.",
            PermanentType::Enchantment,
            None,
        ),
        (
            "Enchantment",
            "You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types.",
            PermanentType::Artifact,
            Some(PermanentType::Enchantment),
        ),
        (
            "Enchantment",
            "You may have this enchantment enter as a copy of any land on the battlefield, except it's an enchantment in addition to its other types.",
            PermanentType::Land,
            Some(PermanentType::Enchantment),
        ),
    ] {
        let source = probe(type_line, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert!(card.abilities[0].display.is_some());
        assert_eq!(
            decode_static_operation(&card.abilities[0].program),
            Ok(StaticOperation::EntersAsCopy {
                pool: battlefield(target),
                copy_colors: true,
                retain_companion_ability: false,
                changes: vizier_content_magic::EntryCopyChanges::default(),
            })
        );
        let changes = card.abilities[0]
            .tokens
            .iter()
            .map(|token| (token.permanent_types.clone(), token.copy_changes.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            changes,
            added
                .map(|kind| (vec![kind], vec![CopyChange::AddCardTypes]))
                .into_iter()
                .gather::<Vec<_>>()
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn optional_entry_copy_refuses_unsupported_operands_and_linked_abilities() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
    "active":"SourceEntering", "event":{"Enter":{"objects":{"kind":"SameObject","args":{"kind":"Source"}}}},
    "body":{"instructions":[{"kind":"Optional","args":{"decider":{"kind":"AbilityController"},"body":{"instructions":[
        {"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"Entry":{"CopyOf":{
            "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"CardType","args":"Creature"}}},
            "exceptions":[],"until":null
        }}}}},"result":u32::MAX}}
    ]}}}]}}});
    for edit in 0..10 {
        let mut value = base.clone();
        if edit == 7 {
            value["args"]["event"]["Enter"]["objects"]["args"]["kind"] = "EventSubject".into();
        }
        if edit == 8 {
            value["args"]["body"]["instructions"][0]["args"]["decider"]["kind"] = "Active".into();
        }
        let optional = &mut value["args"]["body"]["instructions"][0]["args"];
        let copy = &mut optional["body"]["instructions"][0]["args"]["operation"]["args"]["change"]
            ["Entry"]["CopyOf"];
        match edit {
            0 | 7 | 8 => {}
            1 => copy["objects"]["args"]["scope"]["Shared"] = "Graveyard".into(),
            2 => copy["objects"]["args"]["kind"] = "Card".into(),
            3 => copy["objects"]["args"]["filter"]["args"] = "Instant".into(),
            4 => copy["exceptions"] = serde_json::json!([{"kind":"KeepColors"}]),
            5 => copy["exceptions"] = serde_json::json!([{"kind":"KeepName"}]),
            6 => {
                copy["exceptions"] =
                    serde_json::json!([{"kind":"AddCardTypes","args":["Artifact", "Enchantment"]}]);
            }
            9 => copy["until"] = serde_json::json!("EndOfTurn"),
            _ => unreachable!(),
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        // Edit 3 names a type that no permanent has, so nothing can be copied.
        // A list of two added card types is one exception. Edit 9 is a copy
        // that ends at end of turn (rule 611.2a).
        assert_eq!(result.is_ok(), matches!(edit, 0 | 3 | 6 | 9), "edit {edit}");
    }
}

#[test]
fn optional_entry_copy_links_the_granted_trigger() {
    use crate::oracle_node::CompilePath;
    let source = probe(
        "Creature — Shapeshifter",
        "You may have this creature enter as a copy of any creature on the battlefield, except it doesn't copy that creature's color and it has \"At the beginning of your upkeep, you may have this creature become a copy of target creature, except it doesn't copy that creature's color and it has this ability.\"",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        vizier_content_magic::decode_static_operation(&card.abilities[0].program),
        Ok(vizier_content_magic::StaticOperation::EntersAsCopy {
            pool: battlefield(crate::PermanentType::Creature),
            copy_colors: false,
            retain_companion_ability: true,
            changes: vizier_content_magic::EntryCopyChanges::default(),
        })
    );
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    assert_eq!(card.abilities[1].spec.targets.len(), 1);
    let trigger = card.abilities[1].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::MayBecomeCopyOfTarget,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn prevention_either_and_attacking_nonflying_compile_normally() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text, action) in [
        (
            "Land",
            "{T}: Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.",
            ActionKind::CreateObjectCombatDamagePrevention,
        ),
        (
            "Artifact",
            "{5}, {T}: Prevent all damage that would be dealt to you this turn by attacking creatures without flying.",
            ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention,
        ),
    ] {
        let source = probe(type_line, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some());
        assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind, inputs, .. } if *kind == action && inputs.len() == 1)));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn prevention_either_requires_identical_objects_and_exact_event_options() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ValueType};
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Either":[
            {"Damage":{"grouping":"SourceRecipient","kind":"Combat","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":3,"index":0}}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
            {"Damage":{"grouping":"SourceRecipient","kind":"Combat","recipients":"Any","source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":3,"index":0}}},"subject":"Recipient"}}
        ]}, "limit":"UntilExpired", "duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for edit in 0..8 {
        let mut json = base.clone();
        if edit == 1 {
            json["args"]["event"]["Either"][1]["Damage"]["sources"]["args"]["args"]["slot"] =
                4.into();
        }
        if edit == 2 {
            json["args"]["event"]["Either"][0]["Damage"]["kind"] = "Any".into();
        }
        if edit == 3 {
            json["args"]["event"]["Either"][1]["Damage"]["grouping"] = "Batch".into();
        }
        if edit == 4 {
            json["args"]["limit"] = "NextOccurrence".into();
        }
        if edit == 5 {
            json["args"]["event"]["Either"][1]["Damage"]["source_kind"] = "Any".into();
        }
        if edit == 6 {
            json["args"]["event"]["Either"]
                .as_array_mut()
                .unwrap()
                .reverse();
        }
        if edit == 7 {
            json["args"]["event"]["Either"][0]["Damage"]["subject"] = "Source".into();
        }
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(3, 0, target, true);
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        // All damage to the target and combat damage by it are not one
        // combat action. They are two general effects.
        let combined = edit == 0 || edit == 6;
        assert_eq!(result.is_ok(), combined || edit == 2, "edit {edit}");
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert_eq!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateObjectCombatDamagePrevention, inputs, .. } if inputs == &vec![target])), combined);
        if edit == 2 {
            super::replacements_tests::assert_to_and_by(&program, target);
        }
    }
}

#[test]
fn attacking_nonflying_prevention_rejects_near_misses() {
    use super::bindings::Scope;
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
            "recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "source_kind":"Permanent", "sources":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"Not","args":{"kind":"HasKeyword","args":{"kind":"Flying"}}},
                {"kind":"Attacking"}]}, "subject":"Recipient"}},
        "limit":"UntilExpired", "duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for edit in 0..8 {
        let mut json = base.clone();
        if edit == 1 {
            json["args"]["event"]["Damage"]["sources"]["args"][2]["kind"] = "Blocking".into();
        }
        if edit == 2 {
            json["args"]["event"]["Damage"]["sources"]["args"][1]["args"]["args"]["kind"] =
                "Trample".into();
        }
        if edit == 3 {
            json["args"]["event"]["Damage"]["source_kind"] = "Any".into();
        }
        if edit == 4 {
            json["args"]["event"]["Damage"]["recipients"] = "Any".into();
        }
        if edit == 5 {
            json["args"]["limit"] = "NextOccurrence".into();
        }
        if edit == 6 {
            json["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 7 {
            json["args"]["event"]["Damage"]["sources"]["args"]
                .as_array_mut()
                .unwrap()
                .reverse();
        }
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope::default();
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        assert_eq!(result.is_ok(), edit == 0 || edit == 7, "edit {edit}");
    }
}

#[test]
fn chosen_source_prevention_retains_choice_color_limit_and_damage_kind() {
    use super::bindings::{Extent, Scope};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation};
    let choice = serde_json::json!({"kind":"Effect","args":{"result":7,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"DamageSources","args":{"kind":"Color","args":"Red"}},"count":{"Exactly":{"kind":"Constant","args":1}},"constraints":[]}}}});
    let replacement = serde_json::json!({"kind":"Effect","args":{"result":8,"operation":{"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Any","sources":{"kind":"SameObject","args":{"kind":"Result","args":{"result":7,"phase":"Before","index":0}}},"subject":"Recipient"}},
        "limit":"NextOccurrence","duration":"EndOfTurn","body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }}}});
    for (name, color) in [
        ("White", crate::ManaColor::White),
        ("Blue", crate::ManaColor::Blue),
        ("Black", crate::ManaColor::Black),
        ("Red", crate::ManaColor::Red),
        ("Green", crate::ManaColor::Green),
    ] {
        let mut colored = choice.clone();
        colored["args"]["operation"]["args"]["objects"]["args"]["args"] = name.into();
        let program: ir::Program = serde_json::from_value(
            serde_json::json!({"instructions": [colored, replacement.clone()]}),
        )
        .unwrap();
        let mut scope = Scope {
            extent: Extent::Whole,
            created_replacement_frame: Some(true),
            final_step: true,
            ..Scope::default()
        };
        assert!(
            super::body::lower_program(
                &mut super::context::Lowering::default(),
                &mut scope,
                &program
            )
            .is_ok()
        );
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == i64::from(color.runtime_bit()))));
    }
    for edit in 0..8 {
        let mut choice = choice.clone();
        let mut replacement = replacement.clone();
        if edit == 1 {
            replacement["args"]["operation"]["args"]["limit"] = "UntilExpired".into();
        }
        if edit == 2 {
            replacement["args"]["operation"]["args"]["event"]["Damage"]["sources"]["args"]["args"]
                ["result"] = 6.into();
        }
        if edit == 3 {
            choice["args"]["operation"]["args"]["player"]["kind"] = "Active".into();
        }
        if edit == 4 {
            choice["args"]["operation"]["args"]["objects"]["args"]["args"] = "Colorless".into();
        }
        if edit == 5 {
            replacement["args"]["operation"]["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 6 {
            replacement["args"]["operation"]["args"]["event"]["Damage"]["sources"]["args"]["args"]
                ["phase"] = "After".into();
        }
        if edit == 7 {
            replacement["args"]["operation"]["args"]["duration"] = "Indefinite".into();
        }
        let program: ir::Program =
            serde_json::from_value(serde_json::json!({"instructions": [choice, replacement]}))
                .unwrap();
        let mut scope = Scope {
            extent: Extent::Whole,
            created_replacement_frame: Some(true),
            final_step: true,
            ..Scope::default()
        };
        assert_eq!(
            super::body::lower_program(
                &mut super::context::Lowering::default(),
                &mut scope,
                &program
            )
            .is_ok(),
            // Edits 1 and 5 prevent all the damage of the turn, or one time
            // of combat damage only (rules 609.7a and 615.1).
            matches!(edit, 0 | 1 | 5),
            "edit {edit}"
        );
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateDamageEffect,
                    ..
                }
            )),
            matches!(edit, 0 | 1 | 5)
        );
        let constant = |wanted| {
            program.operations.iter().find_map(|op| {
                if let Operation::ConstInt { out, value } = op
                    && *out == wanted
                {
                    Some(*value)
                } else if let Operation::ConstBool { out, value } = op
                    && *out == wanted
                {
                    Some(i64::from(*value))
                } else {
                    None
                }
            })
        };
        // The kind of damage and whether one time uses the effect up.
        let created = program.operations.iter().find_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::CreateDamageEffect,
                inputs,
                ..
            } = op
            {
                Some((constant(inputs[0]), constant(inputs[5])))
            } else {
                None
            }
        });
        let stated = |kind: vizier_rules::PreventedDamage, once: bool| {
            (Some(kind.tag()), Some(i64::from(once)))
        };
        let expected = match edit {
            0 => Some(stated(vizier_rules::PreventedDamage::All, true)),
            1 => Some(stated(vizier_rules::PreventedDamage::All, false)),
            5 => Some(stated(vizier_rules::PreventedDamage::Combat, true)),
            _ => None,
        };
        assert_eq!(created, expected, "edit {edit} {program:?}");
        if edit == 0 {
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { value, .. } if *value == i64::from(crate::ManaColor::Red.runtime_bit()))));
        }
    }
}

#[test]
fn chosen_damage_source_compiles_normally_with_metadata() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Capability, Operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (type_line, text, action) in [
        (
            "Enchantment",
            "{2}: The next time an artifact source of your choice would deal damage to you this turn, prevent that damage.",
            ActionKind::CreateDamageEffect,
        ),
        (
            "Enchantment",
            "{1}{W}: The next time a black or red source of your choice would deal damage to you this turn, prevent that damage.",
            ActionKind::CreateDamageEffect,
        ),
        (
            "Artifact",
            "{T}, Sacrifice this artifact: The next time a source of your choice would deal damage to you this turn, prevent half that damage, rounded down.",
            ActionKind::CreateDamageEffect,
        ),
        (
            "Artifact",
            "{1}: The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but 1 of that damage.",
            ActionKind::CreateUnblockedCombatDamagePrevention,
        ),
        (
            "Instant",
            "The next time a source of your choice would deal damage to you this turn, prevent that damage. You gain life equal to the damage prevented this way.",
            ActionKind::CreateDamageEffect,
        ),
        (
            "Instant",
            "The next time a source of your choice would deal damage to you this turn, instead that source deals that much damage to you and Replacement Probe deals that much damage to that source's controller.",
            ActionKind::CreateChosenSourceDamageReflection,
        ),
        (
            "Creature — Mercenary",
            "{3}: The next time this creature would deal damage to you this turn, prevent that damage. Any player may activate this ability.",
            ActionKind::CreateDamageEffect,
        ),
        (
            "Artifact",
            "{1}: The next time a source of your choice would deal damage to target creature this turn, that source deals that damage to you instead.",
            ActionKind::CreateDamageEffect,
        ),
    ] {
        let source = probe(type_line, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some());
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(action))
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction { kind, .. } if *kind == action
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn chosen_damage_source_refuses_intervening_or_unconsumed_instructions() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    let choice = serde_json::json!({"kind":"Effect","args":{"result":7,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"DamageSources","args":{"kind":"Any"}},"count":{"Exactly":{"kind":"Constant","args":1}},"constraints":[]}}}});
    let replacement = serde_json::json!({"kind":"Effect","args":{"result":8,"operation":{"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Any","sources":{"kind":"SameObject","args":{"kind":"Result","args":{"result":7,"phase":"Before","index":0}}},"subject":"Recipient"}},
        "limit":"NextOccurrence","duration":"EndOfTurn","body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }}}});
    let other = serde_json::json!({"kind":"Effect","args":{"result":9,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}}}});
    for instructions in [
        vec![choice.clone()],
        vec![choice.clone(), other, replacement.clone()],
        vec![choice.clone(), replacement.clone(), replacement.clone()],
    ] {
        let program: ir::Program =
            serde_json::from_value(serde_json::json!({"instructions":instructions})).unwrap();
        let mut scope = Scope {
            extent: Extent::Whole,
            created_replacement_frame: Some(true),
            ..Scope::default()
        };
        assert!(
            super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_err()
        );
    }
}

#[test]
fn chosen_damage_source_consumers_preserve_replacement_operands() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind};
    let choice = serde_json::json!({"kind":"Effect","args":{"result":7,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"DamageSources","args":{"kind":"Any"}},"count":{"Exactly":{"kind":"Constant","args":1}},"constraints":[]}}}});
    let replacement = serde_json::json!({"kind":"Effect","args":{"result":8,"operation":{"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Any","sources":{"kind":"SameObject","args":{"kind":"Result","args":{"result":7,"phase":"Before","index":0}}},"subject":"Recipient"}},
        "limit":"NextOccurrence","duration":"EndOfTurn","body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":1}}]}
    }}}});
    // Each body is one side of the general damage effect.
    for form in 0..3 {
        let mut replacement = replacement.clone();
        let args = &mut replacement["args"]["operation"]["args"];
        if form == 1 {
            args["body"]["instructions"][0]["args"]["operation"]["args"]["change"] = serde_json::json!({"PreventDamage":{"UpTo":{"kind":"Divide","args":{"numerator":{"kind":"EventAmount"},"denominator":{"kind":"Constant","args":2},"rounding":"Down"}}}});
        } else if form == 2 {
            args["body"]["instructions"].as_array_mut().unwrap().push(serde_json::json!({"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Performed","args":1}}}}}));
        }
        let program: ir::Program = serde_json::from_value(
            serde_json::json!({"instructions":[choice.clone(), replacement]}),
        )
        .unwrap();
        let mut scope = Scope {
            extent: Extent::Whole,
            created_replacement_frame: Some(true),
            ..Scope::default()
        };
        assert!(
            super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_ok(),
            "form {form}"
        );
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::ChooseDamageSource,
                continuation_slot: Some(0),
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CreateDamageEffect,
                ..
            }
        )));
    }
    let mut unrelated = replacement;
    unrelated["args"]["operation"]["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Performed","args":2}}}}}));
    let program: ir::Program =
        serde_json::from_value(serde_json::json!({"instructions":[choice, unrelated]})).unwrap();
    let mut scope = Scope {
        extent: Extent::Whole,
        created_replacement_frame: Some(true),
        ..Scope::default()
    };
    assert!(super::body::lower_program(&mut Lowering::default(), &mut scope, &program).is_err());
}

#[test]
fn damage_dealer_prevention_preserves_operands_and_refuses_other_events() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
            "recipients":"Any","source_kind":"Permanent",
            "sources":{"kind":"SameObject","args":{"kind":"Target","args":{"slot":3,"index":0}}},
            "subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{
            "operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},
            "result":u32::MAX}}]}
    }});
    for variant in 0..6 {
        let mut json = base.clone();
        match variant {
            0 => {}
            1 => {
                json["args"]["event"]["Damage"]["recipients"] = serde_json::json!({"Players":{"kind":"One","args":{"kind":"AbilityController"}}});
            }
            2 => json["args"]["event"]["Damage"]["kind"] = serde_json::json!("Combat"),
            3 => json["args"]["limit"] = serde_json::json!("NextOccurrence"),
            4 => json["args"]["duration"] = serde_json::json!("Indefinite"),
            5 => json["args"]["event"]["Damage"]["source_kind"] = serde_json::json!("Any"),
            n => panic!("unexpected case {n}"),
        }
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(3, 0, target, true);
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        // Combat has an independent source-only implementation. Damage to one
        // player and "the next time" are general prevention effects. The
        // other variants cannot use this all-damage action.
        if variant == 0 || variant == 1 || variant == 3 {
            assert!(result.is_ok(), "{variant}");
        }
        if variant != 0 && variant != 1 && variant != 2 && variant != 3 {
            assert!(result.is_err(), "{variant}");
        }
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert_eq!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::InstallObjectDamagePrevention, inputs, .. } if inputs == &vec![target])), variant == 0);
        if variant == 1 {
            super::replacements_tests::assert_protects_controller_from(&program, target);
        }
    }
}

#[test]
fn flying_damage_dealer_compiles_with_normal_path_and_metadata() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe(
        "Artifact Creature — Scarecrow",
        "{6}, {T}: Prevent all damage that would be dealt to you this turn by creatures with flying.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.display.is_some());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::SpecialDamagePrevention,
            continuation_slot: Some(_),
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn flying_dealer_prevention_refuses_changed_recipient_limit_and_filter() {
    use super::bindings::{Extent, Scope};
    use super::context::Lowering;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind};

    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
            "recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
            "source_kind":"Permanent","sources":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},{"kind":"HasKeyword","args":{"kind":"Flying"}}]},
            "subject":"Recipient"}},
        "limit":"UntilExpired","duration":"EndOfTurn",
        "body":{"instructions":[{"kind":"Effect","args":{
            "operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},
            "result":u32::MAX}}]}
    }});
    for variant in 0..6 {
        let mut json = base.clone();
        match variant {
            0 => {}
            1 => json["args"]["event"]["Damage"]["recipients"] = serde_json::json!("Any"),
            2 => json["args"]["limit"] = serde_json::json!("NextOccurrence"),
            3 => json["args"]["duration"] = serde_json::json!("Indefinite"),
            4 => json["args"]["event"]["Damage"]["kind"] = serde_json::json!("Combat"),
            5 => {
                json["args"]["event"]["Damage"]["sources"]["args"][1]["args"]["kind"] =
                    serde_json::json!("Vigilance");
            }
            n => panic!("unexpected case {n}"),
        }
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!()
        };
        let mut scope = Scope {
            extent: Extent::Whole,
            final_step: true,
            ..Scope::default()
        };
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        assert_eq!(result.is_ok(), variant == 0, "{variant}");
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::SpecialDamagePrevention,
                    continuation_slot: Some(_),
                    ..
                }
            )),
            variant == 0
        );
    }
}

#[test]
fn target_dealer_shield_composes_with_a_snapshot_pump() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "{2}, {T}: Prevent all damage that would be dealt this turn by target creature you control. That creature gets +0/+X until end of turn, where X is its mana value.";
    let (path, card) = compiler.compile_with_path(&probe("Artifact", text), &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.display.is_some());
    assert_eq!(ability.spec.targets.len(), 1);
    for action in [
        ActionKind::InstallObjectDamagePrevention,
        ActionKind::CreateContinuousEffect,
    ] {
        assert!(
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == action))
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_combat_marker_refuses_other_shields_or_capture_writes() {
    use super::emit::Emitter;
    use vizier_rules::{ActionKind, Operation, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE, ValueType};
    let mut emitter = Emitter::default();
    let target = emitter.target(ValueType::Target);
    let marker = emitter.register(ValueType::Bool);
    emitter.push(Operation::Capture {
        capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
        value: marker,
    });
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateObjectCombatDamagePrevention,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    });
    assert!(emitter.source_combat_marker_isolated());
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateObjectCombatDamagePrevention,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    });
    assert!(!emitter.source_combat_marker_isolated());
    let mut emitter = Emitter::default();
    let target = emitter.target(ValueType::Target);
    let marker = emitter.register(ValueType::Bool);
    emitter.push(Operation::Capture {
        capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
        value: marker,
    });
    emitter.push(Operation::Capture {
        capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
        value: marker,
    });
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateObjectCombatDamagePrevention,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    });
    assert!(!emitter.source_combat_marker_isolated());
}

#[test]
fn battlefield_damage_prevention_normal_program_and_catalog() {
    use crate::oracle_node::CompilePath;
    use crate::{
        StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
        StaticRestriction,
    };
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe(
        "Creature — Treefolk",
        "Prevent all damage that would be dealt to this creature by artifact sources.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.display.is_some());
    assert_eq!(
        crate::decode_static_restriction(&ability.program).unwrap(),
        StaticRestriction::DamageInterception {
            source: StaticDamageSource::PermanentTypes(vec![crate::PermanentType::Artifact]),
            recipient: StaticDamageRecipient::Source,
            condition: StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::Prevent,
        }
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn battlefield_damage_prevention_rejects_unrepresented_operands() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"Source"}}},"source_kind":"Any","sources":{"kind":"CardType","args":"Artifact"},"subject":"Recipient"}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for edit in 0..6 {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["event"]["Damage"]["subject"] = "Source".into();
        }
        if edit == 2 {
            node["args"]["event"]["Damage"]["sources"] =
                serde_json::json!({"kind":"Not","args":{"kind":"CardType","args":"Artifact"}});
        }
        if edit == 3 {
            node["args"]["event"]["Damage"]["recipients"] = serde_json::json!({"Objects":{"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}}});
        }
        if edit == 4 {
            node["args"]["body"]["instructions"] = serde_json::json!([]);
        }
        if edit == 5 {
            node["args"]["event"]["Damage"]["recipients"] = serde_json::json!("Any");
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        match result {
            Ok(node) => assert!(
                matches!((edit, typed_rule(&node)), (0, false) | (2 | 5, true)),
                "edit {edit}"
            ),
            Err(_) => assert!(matches!(edit, 1 | 3 | 4), "edit {edit}"),
        }
    }
    let ability: ir::Ability = serde_json::from_value(base).unwrap();
    let mut lowering = super::context::Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(super::replacement::lower_replacement(&mut lowering, &ability).is_err());
}

#[test]
fn battlefield_damage_attached_dealer_and_recipient_programs() {
    use crate::{
        StaticDamageCondition as Condition, StaticDamageOutcome as Outcome,
        StaticDamageRecipient as Recipient, StaticDamageSource as Source, StaticRestriction,
    };
    use oracle_ir_grammar::model::ir;
    let attached = serde_json::json!({"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}});
    for (dealer, recipient, combat) in [
        (true, false, false),
        (true, false, true),
        (false, true, false),
    ] {
        let event = serde_json::json!({"grouping":"SourceRecipient", "kind":if combat {"Combat"} else {"Any"}, "recipients":if recipient {serde_json::json!({"Objects":attached.clone()})} else {serde_json::json!("Any")}, "source_kind":if dealer {"Permanent"} else {"Any"}, "sources":if dealer {attached.clone()} else {serde_json::json!({"kind":"Any"})}, "subject":"Recipient"});
        let node = serde_json::json!({"kind":"Replacement","args":{"active":"Battlefield","event":{"Damage":event},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}}});
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let mut lowering = super::context::Lowering::default();
        lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
        let node = super::replacement::lower_replacement(&mut lowering, &ability).unwrap();
        if let super::NodeAbility::Static(node) = node {
            assert_eq!(
                crate::decode_static_restriction(&node.program).unwrap(),
                StaticRestriction::DamageInterception {
                    source: if dealer {
                        Source::AttachedObject
                    } else {
                        Source::Any
                    },
                    recipient: if recipient {
                        Recipient::AttachedObject
                    } else {
                        Recipient::All
                    },
                    condition: if combat {
                        Condition::CombatOnly
                    } else {
                        Condition::Always
                    },
                    outcome: Outcome::Prevent,
                }
            );
        } else {
            panic!("expected static restriction");
        }
        assert!(super::attachment::lower_granted(&mut lowering, &ability).is_err());
    }
}

#[test]
fn battlefield_damage_redirect_checks_catalog_operands() {
    use crate::{
        StaticDamageCondition as Condition, StaticDamageOutcome as Outcome,
        StaticDamageRecipient as Recipient, StaticDamageSource as Source, StaticRestriction,
    };
    use oracle_ir_grammar::model::ir;
    let host = serde_json::json!({"kind":"AttachedTo","args":{"kind":"Source"}});
    for to_host in [true, false] {
        let recipients = if to_host {
            serde_json::json!({"Players":{"kind":"One","args":{"kind":"AbilityController"}}})
        } else {
            serde_json::json!({"Objects":{"kind":"SameObject","args":host.clone()}})
        };
        let destination = if to_host {
            serde_json::json!({"kind":"Objects","args":{"kind":"One","args":host.clone()}})
        } else {
            serde_json::json!({"kind":"Players","args":{"kind":"One","args":{"kind":"ControllerOf","args":host.clone()}}})
        };
        let node = serde_json::json!({"kind":"Replacement","args":{"active":"Battlefield","event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":recipients,"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":destination}}}},"result":u32::MAX}}]}}});
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let mut lowering = super::context::Lowering::default();
        lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
        let lowered = super::replacement::lower_replacement(&mut lowering, &ability).unwrap();
        if let super::NodeAbility::Static(node) = lowered {
            assert_eq!(
                crate::decode_static_restriction(&node.program).unwrap(),
                StaticRestriction::DamageInterception {
                    source: Source::Any,
                    recipient: if to_host {
                        Recipient::Controller
                    } else {
                        Recipient::AttachedObject
                    },
                    condition: Condition::Always,
                    outcome: if to_host {
                        Outcome::RedirectToAttachedObject
                    } else {
                        Outcome::RedirectToAttachedObjectController
                    }
                }
            );
        } else {
            panic!("expected static restriction");
        }
    }
}

#[test]
fn battlefield_either_attached_prevention_program_and_metadata() {
    use crate::oracle_node::CompilePath;
    use crate::{
        StaticDamageCondition as Condition, StaticDamageOutcome as Outcome,
        StaticDamageRecipient as Recipient, StaticDamageSource as Source, StaticRestriction,
    };
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (word, condition) in [("", Condition::Always), ("combat ", Condition::CombatOnly)] {
        let source = probe(
            "Enchantment — Aura",
            &format!(
                "Enchant creature\nPrevent all {word}damage that would be dealt to and dealt by enchanted creature."
            ),
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[1];
        assert!(ability.display.is_some());
        assert_eq!(
            crate::decode_static_restriction(&ability.program).unwrap(),
            StaticRestriction::DamageInterception {
                source: Source::Any,
                recipient: Recipient::AttachedObjectAndSource,
                condition,
                outcome: Outcome::Prevent,
            }
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn battlefield_mana_replacements_normal_program_and_catalog() {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{
        BasicLandType as L, ManaColor as C, ManaKind as M, StaticOperation as S,
    };
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (index, text) in [
        "If tapped for mana, Plains produce {R}, Islands produce {G}, Swamps produce {W}, Mountains produce {U}, and Forests produce {B} instead of any other type.",
        "If tapped for mana, Plains produce {R}, Swamps produce {G}, Mountains produce {W}, and Forests produce {B} instead of any other type.",
        "If a land is tapped for mana, it produces colorless mana instead of any other type.",
        "If a land is tapped for mana, it produces {B} instead of any other type.",
    ].into_iter().enumerate() {
        let source = probe("Enchantment", text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        let expected = match index {
            0 => vec![(L::Plains, C::Red), (L::Island, C::Green), (L::Swamp, C::White), (L::Mountain, C::Blue), (L::Forest, C::Black)].into_iter().map(|(from, to)| S::ReplaceBasicLandMana { from, to }).gather(),
            1 => vec![(L::Plains, C::Red), (L::Swamp, C::Green), (L::Mountain, C::White), (L::Forest, C::Black)].into_iter().map(|(from, to)| S::ReplaceBasicLandMana { from, to }).gather(),
            2 => vec![S::LandManaProduction(M::Colorless)],
            3 => vec![S::LandManaProduction(M::Black)],
            _ => unreachable!(),
        };
        assert_eq!(vizier_content_magic::decode_static_operations(&ability.program), Ok(expected), "{text}");
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Battlefield]);
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(selector.permanent_types, [crate::PermanentType::Land]);
        assert_eq!(selector.controller, crate::StaticControllerScope::Any);
        assert!(ability.display.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert_eq!(catalog.abilities[0].static_contributions.len(), 1);
    }
}

#[test]
fn battlefield_either_attached_prevention_checks_each_operand() {
    use oracle_ir_grammar::model::ir;
    let attached = serde_json::json!({"kind":"SameObject","args":{"kind":"AttachedTo","args":{"kind":"Source"}}});
    let to = serde_json::json!({"Damage":{"grouping":"SourceRecipient","kind":"Combat","recipients":{"Objects":attached.clone()},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}});
    let by = serde_json::json!({"Damage":{"grouping":"SourceRecipient","kind":"Combat","recipients":"Any","source_kind":"Permanent","sources":attached,"subject":"Recipient"}});
    let base = serde_json::json!({"kind":"Replacement","args":{"active":"Battlefield","event":{"Either":[to,by]},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}}});
    let mut fixed = Vec::new();
    let mut typed = Vec::new();
    for edit in 0..16 {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["event"]["Either"]
                .as_array_mut()
                .unwrap()
                .swap(0, 1);
        }
        if edit == 2 {
            node["args"]["event"]["Either"][1]["Damage"]["kind"] = "Any".into();
        }
        if edit == 3 {
            node["args"]["event"]["Either"][0]["Damage"]["subject"] = "Source".into();
        }
        if edit == 4 {
            node["args"]["event"]["Either"][1]["Damage"]["grouping"] = "Batch".into();
        }
        if edit == 5 {
            node["args"]["event"]["Either"][1]["Damage"]["source_kind"] = "Any".into();
        }
        if edit == 6 {
            node["args"]["event"]["Either"][0]["Damage"]["recipients"]["Objects"]["args"]["args"]
                ["kind"] = "EventSubject".into();
        }
        if edit == 7 {
            node["args"]["event"]["Either"][1]["Damage"]["sources"]["args"]["args"]["kind"] =
                "EventSubject".into();
        }
        if edit == 8 {
            node["args"]["event"]["Either"][1] = node["args"]["event"]["Either"][0].clone();
        }
        if edit == 9 {
            node["args"]["event"]["Either"]
                .as_array_mut()
                .unwrap()
                .pop();
        }
        if edit == 10 {
            node["args"]["body"]["instructions"] = serde_json::json!([]);
        }
        if edit == 11 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
                serde_json::json!({"SetTapped":true});
        }
        if edit == 12 {
            node["args"]["active"] = "Everywhere".into();
        }
        if edit == 13 {
            node["args"]["event"]["Either"][0]["Damage"]["sources"] =
                serde_json::json!({"kind":"CardType","args":"Artifact"});
        }
        if edit == 14 {
            node["args"]["event"]["Either"][1]["Damage"]["recipients"] =
                serde_json::json!({"Objects":{"kind":"SameObject","args":{"kind":"Source"}}});
        }
        if edit == 15 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"] = serde_json::json!({"RedirectDamage":{"amount":"All","recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}}});
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let mut lowering = super::context::Lowering::default();
        lowering.host = Some(super::context::Host::Typed(crate::PermanentType::Creature));
        let result = super::replacement::lower_replacement(&mut lowering, &ability);
        if let Ok(ability) = result {
            if format!("{ability:?}").contains("EmitDamageRule") {
                typed.push(edit);
            } else {
                fixed.push(edit);
            }
        }
    }
    // Another kind, source or recipient is a typed rule of its own.
    assert_eq!((fixed, typed), (vec![0, 1], vec![2, 5, 8, 9, 13, 14]));
    let ability: ir::Ability = serde_json::from_value(base).unwrap();
    assert!(
        super::replacement::lower_replacement(&mut super::context::Lowering::default(), &ability)
            .is_err()
    );
}

#[test]
fn battlefield_mana_replacements_refuse_unbound_or_unrepresented_operands() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"ProduceMana":{"by":null,"sources":{"kind":"CardType","args":"Land"}}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"ReplaceMana":{"units":"All","replacement":{"Production":{"Amount":{"amount":{"kind":"Constant","args":1},"color":"Colorless"}}}}}}},"result":u32::MAX}}]}
    }});
    for edit in 0..6 {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["event"]["ProduceMana"]["by"] =
                serde_json::json!({"kind":"AbilityController"});
        }
        if edit == 2 {
            node["args"]["event"]["ProduceMana"]["sources"] = serde_json::json!({"kind":"Any"});
        }
        if edit == 3 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["ReplaceMana"]
                ["replacement"]["Production"]["Amount"]["amount"]["args"] = 2.into();
        }
        if edit == 4 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["ReplaceMana"]
                ["replacement"]["Production"]["Amount"]["color"] = "Chosen".into();
        }
        if edit == 5 {
            node["args"]["body"]["instructions"] = serde_json::json!([]);
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
    }
    let ability: ir::Ability = serde_json::from_value(base).unwrap();
    let mut lowering = super::context::Lowering::default();
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(super::replacement::lower_replacement(&mut lowering, &ability).is_err());
}

#[test]
fn battlefield_mana_choice_replacements_refuse_invalid_options() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"ProduceMana":{"by":null,"sources":{"kind":"Any"}}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"ReplaceManaChoices":[{"color":"Red","sources":{"kind":"Subtype","args":"Plains"}}]}}},"result":u32::MAX}}]}
    }});
    for edit in 0..6 {
        let mut node = base.clone();
        let choices = &mut node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]
            ["ReplaceManaChoices"];
        if edit == 1 {
            choices[0]["sources"] = serde_json::json!({"kind":"CardType","args":"Land"});
        }
        if edit == 2 {
            choices[0]["color"] = "Colorless".into();
        }
        if edit == 3 {
            choices[0]["color"] = "Chosen".into();
        }
        if edit == 4 {
            choices.as_array_mut().unwrap().push(
                serde_json::json!({"color":"Blue","sources":{"kind":"Subtype","args":"Plains"}}),
            );
        }
        if edit == 5 {
            *choices = serde_json::json!([]);
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        assert_eq!(result.is_ok(), edit == 0, "edit {edit}");
    }
}

#[test]
fn battlefield_damage_replacement_composed_normal_programs() {
    use crate::oracle_node::CompilePath;
    use crate::{
        StaticDamageCondition as C, StaticDamageOutcome as O, StaticDamageRecipient as R,
        StaticDamageSource as S, StaticRestriction as Restriction,
    };
    let cases = [
        (
            "Enchantment",
            "Prevent all damage that would be dealt to creatures you control.",
            Restriction::DamageInterception {
                source: S::Any,
                recipient: R::ControllerCreatures,
                condition: C::Always,
                outcome: O::Prevent,
            },
        ),
        (
            "Creature — Camel",
            "As long as this creature is attacking, prevent all damage Deserts would deal to this creature and to creatures banded with this creature.",
            Restriction::DamageInterception {
                source: S::Subtype("Desert".to_owned()),
                recipient: R::SourceAndCreaturesBandedWithSource,
                condition: C::SourceAttacking,
                outcome: O::Prevent,
            },
        ),
        (
            "Creature — Human Soldier",
            "As long as this creature is untapped, all damage that would be dealt to you by unblocked creatures is dealt to this creature instead.",
            Restriction::DamageInterception {
                source: S::UnblockedCreature,
                recipient: R::Controller,
                condition: C::SourceUntapped,
                outcome: O::RedirectToSource,
            },
        ),
        (
            "Creature — Hellion",
            "If a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.",
            Restriction::DoubleDamageFromControlledOddManaSources,
        ),
    ];
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, expected) in cases {
        let source = probe(type_line, text);
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.display.is_some());
        assert_eq!(
            crate::decode_static_restriction(&ability.program).unwrap(),
            expected
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn battlefield_damage_replacement_operands_refuse_semantic_changes() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield", "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
        "recipients":{"Objects":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}},
        "source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for edit in 0..8 {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["event"]["Damage"]["subject"] = "Source".into();
        }
        if edit == 2 {
            node["args"]["event"]["Damage"]["grouping"] = "Batch".into();
        }
        if edit == 3 {
            node["args"]["event"]["Damage"]["recipients"]["Objects"]["args"][0]["args"] =
                "Artifact".into();
        }
        if edit == 4 {
            node["args"]["event"]["Damage"]["recipients"]["Objects"]["args"][1]["args"]["args"]["kind"] =
                "Active".into();
        }
        if edit == 5 {
            node["args"]["event"]["Damage"]["source_kind"] = "Permanent".into();
        }
        if edit == 6 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
                serde_json::json!({"SetAmount":{"kind":"Constant","args":2}});
        }
        if edit == 7 {
            node["args"]["event"]["Damage"]["recipients"]["Objects"]["args"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"kind":"Tapped"}));
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        // An operand that the typed rule states gives that rule. It never
        // gives the program of the unchanged operands.
        match super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        ) {
            Ok(node) => assert!(
                matches!(
                    (edit, typed_rule(&node)),
                    (0, false) | (3 | 5 | 6 | 7, true)
                ),
                "edit {edit}"
            ),
            Err(_) => assert!(matches!(edit, 1 | 2 | 4), "edit {edit}"),
        }
    }
}

#[test]
fn battlefield_damage_odd_multiplier_rejects_changed_event_operands() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield", "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any",
        "recipients":{"ObjectsAndPlayers":{"objects":{"kind":"Any"},"players":{"kind":"All"}}},
        "source_kind":"Any","sources":{"kind":"AllOf","args":[{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},{"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"SameParity","value":{"kind":"Constant","args":1}}}}}]},"subject":"Recipient"}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"SetAmount":{"kind":"Multiply","args":[{"kind":"Constant","args":2},{"kind":"EventAmount"}]}}}},"result":u32::MAX}}]}
    }});
    for edit in 0..9 {
        let mut node = base.clone();
        let event = &mut node["args"]["event"]["Damage"];
        if edit == 1 {
            event["kind"] = "Combat".into();
        }
        if edit == 2 {
            event["subject"] = "Source".into();
        }
        if edit == 3 {
            event["source_kind"] = "Permanent".into();
        }
        if edit == 4 {
            event["sources"]["args"][1]["args"]["test"]["args"]["value"]["args"] = 0.into();
        }
        if edit == 5 {
            event["recipients"]["ObjectsAndPlayers"]["players"] =
                serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}});
        }
        if edit == 6 {
            event["sources"]["args"][0]["args"]["args"]["kind"] = "Active".into();
        }
        if edit == 7 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["SetAmount"]
                ["args"][0]["args"] = 3.into();
        }
        if edit == 8 {
            node["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["SetAmount"]
                ["args"][1] = serde_json::json!({"kind":"Constant","args":1});
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        assert_eq!(
            super::replacement::lower_replacement(
                &mut super::context::Lowering::default(),
                &ability
            )
            .is_ok(),
            edit == 0,
            "edit {edit}"
        );
    }
}

#[test]
fn battlefield_damage_odd_multiplier_full_printed_metadata() {
    use crate::oracle_node::CompilePath;
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"6985c8a9-9299-461b-8bef-bd2b2c739c11", "name":"Obosh, the Preypiercer",
        "layout":"normal", "mana_cost":"{3}{B/R}{B/R}", "type_line":"Legendary Creature — Hellion Horror",
        "oracle_text":"Companion — Your starting deck contains only cards with odd mana values and land cards. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nIf a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.",
        "power":"3", "toughness":"5", "keywords":["Companion","Double"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.display.is_some()
                && matches!(
                    crate::decode_static_restriction(&ability.program),
                    Ok(crate::StaticRestriction::DoubleDamageFromControlledOddManaSources)
                ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn battlefield_damage_guarded_band_preserves_domain_and_condition() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Conditional","args":{
        "condition":{"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"Attacking"}}}, "otherwise":[],
        "then":[{"kind":"Replacement","args":{"active":"Battlefield",
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","subject":"Recipient","source_kind":"Any","sources":{"kind":"Subtype","args":"Desert"},
        "recipients":{"Objects":{"kind":"AnyOf","args":[{"kind":"SameObject","args":{"kind":"Source"}},{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"BandedWith","args":{"kind":"Source"}}]}]}}}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}}}]
    }});
    for edit in 0..7 {
        let mut node = base.clone();
        if edit == 1 {
            node["args"]["condition"]["args"]["filter"] = serde_json::json!({"kind":"Tapped"});
        }
        if edit == 2 {
            node["args"]["then"][0]["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 3 {
            node["args"]["then"][0]["args"]["event"]["Damage"]["recipients"]["Objects"]["args"]
                [1]["args"][1]["args"]["kind"] = "EventSubject".into();
        }
        if edit == 4 {
            node["args"]["then"][0]["args"]["event"]["Damage"]["recipients"]["Objects"]["args"]
                [0]["args"]["kind"] = "EventSubject".into();
        }
        if edit == 5 {
            node["args"]["then"][0]["args"]["event"]["Damage"]["sources"] =
                serde_json::json!({"kind":"Not","args":{"kind":"Any"}});
        }
        if edit == 6 {
            node["args"]["condition"]["args"]["object"]["kind"] = "EventSubject".into();
        }
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        assert_eq!(
            super::frame::lower_ability(&mut super::context::Lowering::default(), &ability).is_ok(),
            edit == 0,
            "edit {edit}"
        );
    }
}

#[test]
fn spell_damage_union_compiles_to_decoded_restriction_and_catalog() {
    use crate::oracle_node::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe(
        "Enchantment",
        "Cumulative upkeep {1}\nPrevent all damage that would be dealt by instant and sorcery spells.\nCreatures with flying don't untap during their controllers' untap steps.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(card.abilities.len(), 3);
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.spec.resolution_payment.is_some())
    );
    let damage = crate::StaticRestriction::DamageInterception {
        source: crate::StaticDamageSource::CardTypes(vec![
            crate::StaticDamageCardType::Instant,
            crate::StaticDamageCardType::Sorcery,
        ]),
        recipient: crate::StaticDamageRecipient::All,
        condition: crate::StaticDamageCondition::Always,
        outcome: crate::StaticDamageOutcome::Prevent,
    };
    assert!(card.abilities.iter().any(|ability| crate::decode_static_restriction(&ability.program) == Ok(damage.clone())));
    assert!(
        card.abilities
            .iter()
            .any(|ability| crate::decode_static_restriction(&ability.program)
                == Ok(
                    crate::StaticRestriction::DoesNotUntapDuringControllersUntapStep {
                        subject: crate::UntapRestrictionSubject::PermanentTypeAndKeyword {
                            permanent_type: crate::PermanentType::Creature,
                            keyword: crate::GrantedKeyword::Flying
                        },
                    }
                ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn spell_damage_union_refuses_extra_or_narrower_operands() {
    use oracle_ir_grammar::model::ir;
    let original = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield", "event":{"Damage":{"grouping":"SourceRecipient", "kind":"Any", "recipients":"Any", "source_kind":"Spell", "sources":{"kind":"AnyOf", "args":[{"kind":"CardType","args":"Instant"},{"kind":"CardType","args":"Sorcery"}]}, "subject":"Recipient"}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for edit in 0..5 {
        let mut value = original.clone();
        if edit == 1 {
            value["args"]["event"]["Damage"]["sources"]["args"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({"kind":"CardType","args":"Creature"}));
        }
        if edit == 2 {
            value["args"]["event"]["Damage"]["source_kind"] = "Any".into();
        }
        if edit == 3 {
            value["args"]["event"]["Damage"]["sources"]["kind"] = "AllOf".into();
        }
        if edit == 4 {
            value["args"]["event"]["Damage"]["sources"]["args"]
                .as_array_mut()
                .unwrap()
                .clear();
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let result = super::replacement::lower_replacement(
            &mut super::context::Lowering::default(),
            &ability,
        );
        if edit == 0 {
            if let Ok(super::NodeAbility::Static(node)) = result {
                assert_eq!(
                    crate::decode_static_restriction(&node.program),
                    Ok(crate::StaticRestriction::DamageInterception {
                        source: crate::StaticDamageSource::CardTypes(vec![
                            crate::StaticDamageCardType::Instant,
                            crate::StaticDamageCardType::Sorcery
                        ]),
                        recipient: crate::StaticDamageRecipient::All,
                        condition: crate::StaticDamageCondition::Always,
                        outcome: crate::StaticDamageOutcome::Prevent,
                    })
                );
            } else {
                panic!("valid damage union refused");
            }
        } else if let Ok(node) = result {
            // Another set of spells is the typed rule, never the fixed union.
            assert!(edit != 4 && typed_rule(&node), "edit {edit}");
        } else {
            assert_eq!(edit, 4, "edit {edit}");
        }
    }
}

/// Whether an accepted damage replacement states the typed rule.
fn typed_rule(node: &super::NodeAbility) -> bool {
    let super::NodeAbility::Static(node) = node else {
        return false;
    };
    matches!(
        crate::decode_static_restriction(&node.program),
        Ok(crate::StaticRestriction::DamageRule(_))
    )
}

#[path = "destruction_replacement_tests.rs"]
mod destruction;

#[path = "controller_prevention_tests.rs"]
mod controller_prevention_tests;

#[test]
fn conditional_own_entry_counter_parts_keep_condition_and_keyword() {
    use oracle_ir_grammar::model::ir;
    let ability: ir::Ability = serde_json::from_str(r#"{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":[{"args":"Land","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"},{"args":{"kind":"Tapped"},"kind":"Not"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"CountObjects"},"test":{"args":{"comparison":"GreaterOrEqual","value":{"args":5,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":[],"then":[{"args":{"active":"SourceEntering","body":{"instructions":[{"args":{"operation":{"args":{"change":{"AddCounters":{"amount":{"args":2,"kind":"Constant"},"kind":{"PowerToughness":[1,1]}}}},"kind":"ModifyEvent"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"change":{"AddCounters":{"amount":{"args":1,"kind":"Constant"},"kind":{"Named":"LifelinkCounter"}}}},"kind":"ModifyEvent"},"result":4294967294},"kind":"Effect"}]},"event":{"Enter":{"objects":{"args":{"kind":"Source"},"kind":"SameObject"}}}},"kind":"Replacement"}]},"kind":"Conditional"}"#).unwrap();
    let node = super::frame::lower_ability(&mut super::context::Lowering::default(), &ability)
        .expect("the printed conditional entry must lower");
    let super::NodeAbility::Group(group) = node else {
        panic!("expected a group of entry changes");
    };
    assert_eq!(group.parts.len(), 2);
    assert!(group.parts[0].condition.is_some());
    assert_eq!(group.parts[0].condition, group.parts[1].condition);
    let super::NodeAbility::Replacement(first) = &group.parts[0].ability else {
        panic!("first change must be an entry replacement");
    };
    let super::NodeAbility::Replacement(second) = &group.parts[1].ability else {
        panic!("second change must be an entry replacement");
    };
    assert_eq!(first.counter_keyword, None);
    assert_eq!(
        second.counter_keyword,
        Some(crate::GrantedKeyword::Lifelink)
    );
    assert_eq!(
        crate::decode_static_operation(&first.program).unwrap(),
        crate::StaticOperation::EntersWithCounters {
            counter: crate::CounterKind::PlusOnePlusOne,
            count: 2
        }
    );
    assert_eq!(
        crate::decode_static_operation(&second.program).unwrap(),
        crate::StaticOperation::EntersWithCounters {
            counter: crate::CounterKind::Lifelink,
            count: 1
        }
    );
}

#[test]
fn conditional_own_entry_rejects_other_events_and_nonfixed_changes() {
    use oracle_ir_grammar::model::ir;
    let original: serde_json::Value = serde_json::from_str(r#"{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":[{"args":"Land","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"},{"args":{"kind":"Tapped"},"kind":"Not"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"CountObjects"},"test":{"args":{"comparison":"GreaterOrEqual","value":{"args":5,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":[],"then":[{"args":{"active":"SourceEntering","body":{"instructions":[{"args":{"operation":{"args":{"change":{"AddCounters":{"amount":{"args":2,"kind":"Constant"},"kind":{"PowerToughness":[1,1]}}}},"kind":"ModifyEvent"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"change":{"AddCounters":{"amount":{"args":1,"kind":"Constant"},"kind":{"Named":"LifelinkCounter"}}}},"kind":"ModifyEvent"},"result":4294967294},"kind":"Effect"}]},"event":{"Enter":{"objects":{"args":{"kind":"Source"},"kind":"SameObject"}}}},"kind":"Replacement"}]},"kind":"Conditional"}"#).unwrap();
    for edit in 0..6 {
        let mut value = original.clone();
        let replacement = &mut value["args"]["then"][0]["args"];
        match edit {
            0 => replacement["active"] = "Battlefield".into(),
            1 => replacement["event"]["Enter"]["objects"]["args"]["kind"] = "EventSubject".into(),
            2 => {
                replacement["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["AddCounters"]
                    ["amount"] = serde_json::json!({"kind":"CastX","args":{"kind":"Source"}});
            }
            3 => {
                replacement["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["AddCounters"]
                    ["amount"]["args"] = 0.into();
            }
            4 => {
                replacement["body"]["instructions"][0]["args"]["operation"]["args"]["change"] =
                    serde_json::json!({"SetTapped":true});
            }
            5 => {
                value["args"]["otherwise"] = value["args"]["then"].clone();
            }
            _ => unreachable!(),
        }
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        let ir::Ability::Conditional {
            condition,
            then,
            otherwise,
        } = ability
        else {
            panic!("expected conditional");
        };
        assert!(
            super::replacement::conditional_own_entry(
                &mut super::context::Lowering::default(),
                &condition,
                &then,
                &otherwise
            )
            .is_none(),
            "edit {edit}"
        );
    }
}

#[test]
fn printed_conditional_entry_compiles_through_catalog() {
    use crate::oracle_node::CompilePath;
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"494f8c29-7626-43ed-b0b8-fb9afd4cd5d3",
        "name":"Dust Animus", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":"Creature — Spirit", "power":"2", "toughness":"3",
        "oracle_text":"Flying\nIf you control five or more untapped lands, this creature enters with two +1/+1 counters and a lifelink counter on it.\nPlot {1}{W} (You may pay {1}{W} and exile this card from your hand. Cast it as a sorcery on a later turn without paying its mana cost. Plot only as a sorcery.)",
        "keywords":["Flying", "Plot"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_combat_prevention_and_same_target_mana_value_pump_keep_separate_captures() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, QueryKind, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Prevent all combat damage that would be dealt by target creature this turn. That creature gets +0/+X until end of turn, where X is its mana value.";
    let source = probe("Instant", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.continuous_programs.len(), 1);
    let captures = &ability.continuous_programs[0].captures;
    assert!(
        captures
            .iter()
            .all(|capture| capture.tag != SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE)
    );
    let ops = &ability.program.operations;
    let shield = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateObjectCombatDamagePrevention,
                    ..
                }
            )
        })
        .unwrap();
    let query = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::Query {
                    kind: QueryKind::TargetManaValue,
                    ..
                }
            )
        })
        .unwrap();
    let effect = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
        .unwrap();
    assert!(shield < query && query < effect);
    assert!(ops.iter().any(|op| matches!(op, Operation::Capture { capture_tag, .. } if *capture_tag == SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_combat_prevention_pump_does_not_admit_other_compositions() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Prevent all combat damage that would be dealt by target creature this turn. That creature gets +1/+X until end of turn, where X is its mana value.",
        "Prevent all combat damage that would be dealt by target creature this turn. That creature gets +0/+X until end of turn, where X is its mana value. You gain 1 life.",
    ] {
        let (_, result) = compiler.compile_with_path(&probe("Instant", text), &rules);
        assert!(result.is_err(), "unexpected admission: {text}");
    }
}

#[test]
fn entry_distinct_nonland_graveyard_mana_costs() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, QueryKind, ValueType};
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe(
        "Creature — Demon",
        "Flying, deathtouch\nThis creature enters with a +1/+1 counter on it for each different mana cost among nonland cards in your graveyard. (For example, {2}{B} and {1}{B}{B} are different mana costs.)",
    );
    let (path, node) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = node.unwrap();
    let program = &node
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::Query {
                        kind: QueryKind::DistinctManaCosts,
                        ..
                    }
                )
            })
        })
        .unwrap()
        .program;
    let mut count = 0;
    for op in &program.operations {
        if let Operation::Query {
            kind: QueryKind::DistinctManaCosts,
            out,
            inputs,
        } = op
        {
            count += 1;
            assert_eq!(out.value_type, ValueType::Int);
            assert_eq!(inputs.len(), 1);
            assert_eq!(inputs[0].value_type, ValueType::ObjectSet);
            assert!(program.operations.iter().any(|action| matches!(action,
                Operation::ApplyAction { inputs, .. } if inputs.last() == Some(out))));
        }
    }
    assert_eq!(count, 1);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
