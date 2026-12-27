use super::*;

fn octopus() -> ir::TokenDefinition {
    let face: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/octomancer-v240-face.json")).unwrap();
    let ability: ir::Ability = serde_json::from_value(
        face["readings"][0]["card"]["abilities"][0]["args"]["ability"].clone(),
    )
    .unwrap();
    let ir::Ability::Gift { gift, .. } = ability else {
        panic!("gift")
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::CreateTokens { tokens, .. },
            ..
        },
    ] = gift[0].instructions.as_slice()
    else {
        panic!("token creation")
    };
    let ir::TokenRecipe::Defined(definition) = &tokens[0].recipe else {
        panic!("definition")
    };
    definition.clone()
}

#[test]
fn rules_token_literal_creature_uses_typed_characteristics() {
    let definition = octopus();
    let result = recipe(
        &mut Lowering::default(),
        &ir::TokenWords::Rules,
        &ir::TokenRecipe::Defined(definition),
    )
    .unwrap();
    assert_eq!(result.name, "Octopus Token");
    assert_eq!((result.power, result.toughness), (8, 8));
    assert_eq!(result.subtypes, ["Octopus"]);
    assert_eq!(result.colors, [crate::ManaColor::Blue]);
}

#[test]
fn rules_token_refuses_unbound_and_nonliteral_characteristics() {
    let mut definition = octopus();
    definition.chosen_color = true;
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::Defined(definition)
        )
        .is_err()
    );
    let mut definition = octopus();
    definition.power_toughness = None;
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::Defined(definition)
        )
        .is_err()
    );
}

fn mana_symbols() -> Vec<ir::ManaSymbol> {
    serde_json::from_value(serde_json::json!([{"Generic": 1}, {"Color": "Green"}])).unwrap()
}

#[test]
fn defined_with_mana_keeps_cost_and_derives_colors() {
    let mut definition = octopus();
    definition.colors.clear();
    let token = recipe(
        &mut Lowering::default(),
        &ir::TokenWords::Rules,
        &ir::TokenRecipe::DefinedWithMana {
            definition,
            mana_cost: mana_symbols(),
        },
    )
    .unwrap();
    assert_eq!(token.colors, [crate::ManaColor::Green]);
    assert_eq!(
        token.mana_cost.unwrap().symbols,
        [
            crate::ManaSymbol::Generic(1),
            crate::ManaSymbol::Kind(crate::ManaKind::Green),
        ]
    );
    assert_eq!((token.power, token.toughness), (8, 8));
}

#[test]
fn defined_with_mana_refuses_unrepresented_characteristics() {
    let mut definition = octopus();
    definition.colors.clear();
    let mut unsupported = definition.clone();
    unsupported.colors = octopus().colors;
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::DefinedWithMana {
                definition: unsupported,
                mana_cost: mana_symbols(),
            },
        )
        .is_err()
    );
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::DefinedWithMana {
                definition,
                mana_cost: vec![ir::ManaSymbol::X],
            },
        )
        .is_err()
    );
}

#[test]
fn characteristic_token_keeps_program_and_catalog_metadata() {
    let distinct = serde_json::json!({
        "kind": "CountDistinct", "args": {
            "objects": {"kind": "Zone", "args": {
                "kind": "Card", "scope": {"Players": {"players": {"kind": "All"}, "zone": "Graveyard"}},
                "filter": {"kind": "Any"}
            }},
            "property": "CardTypes"
        }
    });
    let mut filtered = distinct.clone();
    filtered["args"]["objects"]["args"]["filter"] =
        serde_json::json!({"kind": "CardType", "args": "Creature"});
    let filtered: ir::Expr = serde_json::from_value(filtered).unwrap();
    assert!(super::super::characteristic::expression(&filtered).is_none());
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind": "Static", "args": {
            "kind": {"CharacteristicDefining": {"contributes_to_color_identity": true, "keyword": null}},
            "affected": {"Objects": {"kind": "One", "args": {"kind": "Source"}}},
            "changes": [{"kind": "SetBasePowerToughness", "args": {
                "power": distinct,
                "toughness": {"kind": "Add", "args": [distinct, {"kind": "Constant", "args": 1}]}
            }}]
        }
    })).unwrap();
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = &ability
    else {
        panic!("static characteristic")
    };
    let node =
        super::super::characteristic::lower(&mut Lowering::default(), kind, affected, changes)
            .unwrap();
    let count = vizier_content_magic::CharacteristicExpression::Count(
        crate::CharacteristicCount::AllGraveyardCardTypes,
    );
    let toughness = vizier_content_magic::CharacteristicExpression::Add(
        Box::new(count.clone()),
        Box::new(vizier_content_magic::CharacteristicExpression::Constant(1)),
    );
    assert_eq!(
        node.program,
        crate::characteristic_count::program(Some(&count), Some(&toughness))
    );
    let mut definition = octopus();
    definition.colors.clear();
    definition.power_toughness = None;
    definition.abilities = vec![ability];
    let token = recipe(
        &mut Lowering::default(),
        &ir::TokenWords::Rules,
        &ir::TokenRecipe::DefinedWithMana {
            definition: definition.clone(),
            mana_cost: mana_symbols(),
        },
    )
    .unwrap();
    assert_eq!(token.abilities.len(), 1);
    assert_eq!(
        token.abilities[0],
        crate::characteristic_count::definition_ast(count.clone(), Some(toughness.clone())).0
    );
    assert_eq!((token.power, token.toughness), (0, 0));
    let mut rejected = definition.clone();
    let ir::Ability::Static { changes, .. } = &mut rejected.abilities[0] else {
        panic!("static")
    };
    let ir::Change::SetBasePowerToughness { power, .. } = &mut changes[0] else {
        panic!("power")
    };
    *power = Some(filtered);
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::DefinedWithMana {
                definition: rejected,
                mana_cost: mana_symbols()
            }
        )
        .is_err()
    );
    let mut missing_toughness = definition;
    let ir::Ability::Static { changes, .. } = &mut missing_toughness.abilities[0] else {
        panic!("static")
    };
    let ir::Change::SetBasePowerToughness {
        toughness: missing, ..
    } = &mut changes[0]
    else {
        panic!("toughness")
    };
    *missing = None;
    assert!(
        recipe(
            &mut Lowering::default(),
            &ir::TokenWords::Rules,
            &ir::TokenRecipe::DefinedWithMana {
                definition: missing_toughness,
                mana_cost: mana_symbols(),
            },
        )
        .is_err()
    );

    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"29fede1b-e379-46d4-93e9-a589c896add6", "name":"Tarmogoyf Nest",
        "layout":"normal", "mana_cost":"{2}{G}", "type_line":"Kindred Enchantment — Lhurgoyf Aura",
        "oracle_text":"Enchant land\nEnchanted land has \"{1}{G}, {T}: Create a Tarmogoyf token.\" (It's a {1}{G} Lhurgoyf creature with \"Tarmogoyf's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.\")",
        "keywords":["Enchant"]
    })).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, compiled) = grammar.compile_with_path(&source, &ruleset);
    assert_eq!(path, super::super::CompilePath::Node);
    let compiled = compiled.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.tokens.len(), 1);
    let token = &catalog.tokens[0];
    assert_eq!(
        catalog.registries.card_names.id_for("Tarmogoyf"),
        Some(token.name)
    );
    assert_eq!(
        catalog.registries.card_types.id_for("Creature"),
        token.type_line.card_types.first().copied()
    );
    assert_eq!(
        catalog.registries.subtypes.id_for("Lhurgoyf"),
        token.type_line.subtypes.first().copied()
    );
    assert_eq!(token.colors.bits(), crate::ManaColor::Green.runtime_bit());
    assert_eq!(token.printed_colors, [crate::ManaColor::Green]);
    assert_eq!(
        catalog.cost(token.mana_cost).unwrap().symbols,
        [
            crate::ManaSymbol::Generic(1),
            crate::ManaSymbol::Kind(crate::ManaKind::Green)
        ]
    );
    assert_eq!(token.abilities.len(), 1);
    let ability = catalog.ability(token.abilities[0]).unwrap();
    let [program] = ability.programs.continuous.as_slice() else {
        panic!("one characteristic program")
    };
    assert_eq!(
        catalog.program(*program).unwrap(),
        &crate::characteristic_count::program(Some(&count), Some(&toughness))
    );
    let creator = catalog
        .abilities
        .iter()
        .find(|ability| ability.token_definitions.contains(&token.id))
        .unwrap();
    let activation = creator.activation.as_ref().unwrap();
    assert!(activation.taps_source);
    assert_eq!(
        catalog.cost(activation.mana_cost.unwrap()).unwrap().symbols,
        [
            crate::ManaSymbol::Generic(1),
            crate::ManaSymbol::Kind(crate::ManaKind::Green)
        ]
    );
    let creation = catalog
        .program(creator.programs.resolution.unwrap())
        .unwrap();
    assert!(creation.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            ..
        }
    )));
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        r#"Enchant land
Enchanted land has "{1}{G}, {T}: Create a Tarmogoyf token.""#
    );
}

#[test]
fn mode_definitions_follow_branch_order_through_evidence_and_catalog() {
    use crate::oracle_node::CompilePath;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (rows, name) in [
        (
            include_str!("../../../../fixtures/cards/sets/MRD/candidates.jsonl"),
            "One Dozen Eyes",
        ),
        (
            include_str!("../../../../fixtures/cards/sets/SNC/candidates.jsonl"),
            "Exhibition Magician",
        ),
    ] {
        let source = serde_json::from_str(
            rows.lines()
                .find(|line| line.contains(&format!(r#""name":"{name}""#)))
                .unwrap(),
        )
        .unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}");
        let card = result.unwrap();
        let ability = card.abilities.iter().find(|a| !a.modes.is_empty()).unwrap();
        let mut changed = ability.clone();
        let choice = changed.spec.mode_choice.as_mut().unwrap();
        assert!(choice.modes.iter().all(|mode| mode.effects.is_empty()));
        assert_eq!(choice.extension.tokens.len(), 2);
        choice.extension.tokens.swap(0, 1);
        assert_ne!(changed.evidence_hash(), ability.evidence_hash());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let choice = catalog
            .abilities
            .iter()
            .find_map(|a| a.mode_choice.as_ref())
            .unwrap();
        let [a, b] = choice.modes.as_slice() else {
            panic!("expected two modes")
        };
        assert_eq!(a.token_definitions.len(), 1);
        assert_eq!(b.token_definitions.len(), 1);
        assert_ne!(a.token_definitions, b.token_definitions);
    }
}

fn creature_creation(tapped: bool, states: &serde_json::Value) -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"CreateTokens", "args": {
            "players":{"kind":"One", "args":{"kind":"AbilityController"}},
            "tokens":[{"amount":{"kind":"Constant", "args":2},
                "recipe":{"Defined":octopus()}, "words":"CreatingEffect"}],
            "entry":{"controller":null, "counters":[], "states":states, "tapped":tapped}
        }
    }))
    .unwrap()
}

fn lower_creation(operation: &ir::Operation) -> Result<Scope, ()> {
    let ir::Operation::CreateTokens {
        players,
        tokens,
        entry,
    } = operation
    else {
        panic!("creation")
    };
    let mut scope = Scope::default();
    create(
        &mut Lowering::default(),
        &mut scope,
        operation,
        players,
        tokens,
        entry,
    )
    .map_err(|_| ())?;
    Ok(scope)
}

#[test]
fn attacking_entry_uses_independent_tapped_and_attacking_operands() {
    use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};
    let attacking = serde_json::json!([{"Attacking":{"player":null,"or_planeswalker":false}}]);
    let scope = lower_creation(&creature_creation(true, &attacking)).unwrap();
    assert_eq!(scope.tokens[0].entry_mode, TokenEntryMode::TappedAttacking);
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let inputs = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            } = op
            {
                Some(inputs)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(inputs.len(), 5);
    assert_eq!(inputs[0].value_type, ValueType::Definition);
    assert_eq!(inputs[1].value_type, ValueType::Player);
    assert_eq!(inputs[2].value_type, ValueType::Int);
    assert_eq!(inputs[3].value_type, ValueType::Bool);
    assert_eq!(inputs[4].value_type, ValueType::Bool);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt {out, value: 2} if *out == inputs[2]))
    );
    for input in &inputs[3..] {
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool {out, value: true} if out == input))
        );
    }
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();

    let tapped_only = lower_creation(&creature_creation(true, &serde_json::json!([]))).unwrap();
    assert_eq!(tapped_only.tokens[0].entry_mode, TokenEntryMode::Tapped);
    let program = tapped_only.emitter.finish(ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ProposeEvent {kind: ProposalKind::CreateToken, inputs} if inputs.len() == 4)));
    // An attacker that an effect creates is tapped only if the effect says
    // so (rules 508.4 and 508.4a).
    let untapped = lower_creation(&creature_creation(false, &attacking)).unwrap();
    assert_eq!(untapped.tokens[0].entry_mode, TokenEntryMode::Standard);
    let program = untapped.emitter.finish(ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op,
    Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }
    if inputs.len() == 5
        && [(inputs[3], false), (inputs[4], true)].iter().all(|(input, expected)| {
            program.operations.iter().any(|op| matches!(op,
                Operation::ConstBool { out, value } if out == input && value == expected))
        }))));
    // A stated player takes the place of the attacking flag. The engine
    // leaves the tokens out of combat if that player is no defending player
    // (rule 508.4a).
    for side in [false, true] {
        let states = serde_json::json!(
            [{"Attacking":{"player":{"kind":"AbilityController"},"or_planeswalker":side}}]
        );
        let creation = lower_creation(&creature_creation(true, &states)).unwrap();
        assert_eq!(
            creation.tokens[0].entry_mode,
            TokenEntryMode::TappedAttacking
        );
        let program = creation.emitter.finish(ProgramKind::TriggerResolution);
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(inputs.len(), 6);
        assert_eq!(inputs[4].value_type, ValueType::Player);
        for (input, expected) in [(inputs[3], true), (inputs[5], side)] {
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ConstBool { out, value } if *out == input && *value == expected)));
        }
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
    assert!(
        lower_creation(&creature_creation(
            true,
            &serde_json::json!([{"Attacking":{"player":null,"or_planeswalker":true}}])
        ))
        .is_err()
    );
}

#[test]
fn attacking_keyword_token_compiles_through_normal_node_path() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"0bbfcfb3-9861-47ba-94e6-cf6243b1b18d", "name":"Leonin Warleader",
        "layout":"normal", "mana_cost":"{2}{W}{W}", "type_line":"Creature — Cat Soldier",
        "power":"4", "toughness":"4", "keywords":[],
        "oracle_text":"Whenever this creature attacks, create two 1/1 white Cat creature tokens with lifelink that are tapped and attacking."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.tokens.len(), 1);
    // The creation instruction owns entry state. The copiable definition
    // stays independent of how this batch enters the battlefield.
    assert_eq!(card.tokens[0].spec.entry_mode, TokenEntryMode::Standard);
    assert_eq!(
        card.abilities[0].tokens[0].entry_mode,
        TokenEntryMode::TappedAttacking
    );
    assert!(card.abilities[0].program.operations.iter().any(|op| matches!(
        op, Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs } if inputs.len() == 5
    )));
    assert_eq!(
        card.tokens[0].spec.keywords,
        [crate::GrantedKeyword::Lifelink]
    );
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
}

fn divided_token_count(
    zone: &serde_json::Value,
    kind: &str,
    filter: &serde_json::Value,
    rounding: &str,
) -> ir::Expr {
    serde_json::from_value(serde_json::json!({
        "kind":"Divide", "args":{
            "numerator":{"kind":"CountObjects", "args":{"kind":"Zone", "args":{
                "scope":zone, "kind":kind, "filter":filter
            }}},
            "denominator":{"kind":"Constant", "args":2}, "rounding":rounding
        }
    }))
    .unwrap()
}

#[test]
fn added_graveyard_name_count_compiles_and_keeps_its_operands() {
    use super::super::CompilePath;
    use vizier_rules::{ObjectPredicate, QueryKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"01f06642-015f-40b4-a940-af576ad9e82c",
        "name":"Goblin Gathering", "layout":"normal", "mana_cost":"{2}{R}",
        "type_line":"Sorcery", "oracle_text":"Create a number of 1/1 red Goblin creature tokens equal to two plus the number of cards named Goblin Gathering in your graveyard."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::CheckedAdd { .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            ..
        }
    )));
    // The spell names its own cards, so cards that count as named so are
    // read too (rule 201.2).
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::Any(terms),
            ..
        } if matches!(
            terms.as_slice(),
            [ObjectPredicate::CardName(_), ObjectPredicate::CountsAsNamed(_)]
        )
    )));
    assert_eq!(card.abilities[0].tokens.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn arithmetic_token_count_refuses_unbound_operand() {
    let mut creation = creature_creation(false, &serde_json::json!([]));
    if let ir::Operation::CreateTokens { tokens, .. } = &mut creation {
        tokens[0].amount = ir::Expr::Add(
            Box::new(ir::Expr::Constant(2)),
            Box::new(ir::Expr::AnnouncedX),
        );
    } else {
        panic!("creation");
    }
    assert!(lower_creation(&creation).is_err());
}

#[test]
fn divided_token_counts_share_the_value_owner_and_controller() {
    use vizier_rules::{IntegerDivisionRounding, ProgramKind, QueryKind, RegionKind};
    let controller = serde_json::json!({"kind":"One", "args":{"kind":"AbilityController"}});
    for (zone, kind, filter, rounding, expected) in [
        (
            serde_json::json!({"Shared":"Battlefield"}),
            "Permanent",
            serde_json::json!({"kind":"AllOf", "args":[
                {"kind":"Subtype", "args":"Zombie"},
                {"kind":"ControlledBy", "args":controller}
            ]}),
            "Down",
            IntegerDivisionRounding::Floor,
        ),
        (
            serde_json::json!({"Players":{"players":controller, "zone":"Graveyard"}}),
            "Card",
            serde_json::json!({"kind":"CardType", "args":"Creature"}),
            "Up",
            IntegerDivisionRounding::Ceiling,
        ),
    ] {
        let mut creation = creature_creation(false, &serde_json::json!([]));
        if let ir::Operation::CreateTokens { tokens, .. } = &mut creation {
            tokens[0].amount = divided_token_count(&zone, kind, &filter, rounding);
        } else {
            panic!("creation")
        }
        let mut scope = lower_creation(&creation).unwrap();
        let player = scope.controller();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        let count = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    ..
                } = op
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        let quotient = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::CheckedDivide {
                    out,
                    dividend,
                    divisor,
                    rounding,
                } = op
                {
                    assert_eq!(*dividend, count);
                    assert_eq!(*rounding, expected);
                    assert!(program.operations.iter().any(
                        |op| matches!(op, Operation::ConstInt {out, value:2} if out == divisor)
                    ));
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }
            if inputs[1] == player && inputs[2] == quotient)));
        if kind == "Card" {
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ResolveRegion { kind: RegionKind::Graveyard, owner: Some(owner), .. } if *owner == player)));
        } else {
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::SelectMatching { inputs, .. } if inputs.contains(&player))));
        }
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn rounded_graveyard_count_preserves_decayed_and_flashback_metadata() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"bbef4d8e-5861-4d50-9589-14b46c71e9af", "name":"Ghoulcaller's Harvest",
        "layout":"normal", "mana_cost":"{B}{G}", "type_line":"Sorcery", "keywords":["Flashback"],
        "oracle_text":"Create X 2/2 black Zombie creature tokens with decayed, where X is half the number of creature cards in your graveyard, rounded up. (A creature with decayed can't block. When it attacks, sacrifice it at end of combat.)\nFlashback {3}{B}{G} (You may cast this card from your graveyard for its flashback cost. Then exile it.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.card.faces[0].flashback_cost.is_some());
    assert_eq!(card.tokens.len(), 1);
    // Decayed is a block restriction and an attack trigger (rule 702.147a).
    // The third definition is the payload of the delayed sacrifice, which
    // the token does not have (rule 603.7).
    assert_eq!(card.tokens[0].spec.abilities.len(), 3);
    let intrinsic = card.tokens[0]
        .abilities
        .iter()
        .filter(|ability| ability.intrinsic)
        .map(|ability| ability.mechanic_id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(intrinsic, ["keyword.decayed", "combat.cant_block"]);
    assert!(
        card.abilities.iter().any(
            |ability| ability.program.operations.iter().any(|op| matches!(
                op,
                Operation::CheckedDivide {
                    rounding: vizier_rules::IntegerDivisionRounding::Ceiling,
                    ..
                }
            ))
        )
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.tokens[0].abilities.len(), 2);
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
}

#[test]
fn divided_token_count_refuses_invalid_divisors_and_unavailable_values() {
    let mut creation = creature_creation(false, &serde_json::json!([]));
    for (numerator, denominator) in [
        (ir::Expr::Constant(3), ir::Expr::Constant(0)),
        (ir::Expr::Constant(3), ir::Expr::Constant(-2)),
        (ir::Expr::Constant(3), ir::Expr::AnnouncedX),
        (ir::Expr::AnnouncedX, ir::Expr::Constant(2)),
    ] {
        if let ir::Operation::CreateTokens { tokens, .. } = &mut creation {
            tokens[0].amount = ir::Expr::Divide {
                numerator: Box::new(numerator),
                denominator: Box::new(denominator),
                rounding: ir::Rounding::Up,
            };
        } else {
            panic!("creation")
        }
        assert!(lower_creation(&creation).is_err());
    }
}

#[test]
fn rounded_object_count_token_compiles_on_normal_node_path() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"69d4ecac-4735-4667-bfc1-c8800b436d08", "name":"Endless Ranks of the Dead",
        "layout":"normal", "mana_cost":"{2}{B}{B}", "type_line":"Enchantment", "keywords":[],
        "oracle_text":"At the beginning of your upkeep, create X 2/2 black Zombie creature tokens, where X is half the number of Zombies you control, rounded down."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.tokens.len(), 1);
    assert_eq!(card.abilities[0].tokens[0].subtypes, ["Zombie"]);
    assert_eq!(
        card.abilities[0].tokens[0].colors,
        [crate::ManaColor::Black]
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::CheckedDivide {
                    rounding: vizier_rules::IntegerDivisionRounding::Floor,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.tokens.len(), 1);
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
}

/// A token recipe names any permanent subtype (rule 205.3), also one that the
/// November 2026 rules added.
#[test]
fn a_token_has_creature_and_land_subtypes() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, cost, types, text, subtypes) in [
        (
            "00000000-0000-4000-8000-000000205301",
            "Awaken the Woods",
            "{X}{G}{G}",
            "Sorcery",
            "Create X 1/1 green Forest Dryad land creature tokens. (They're affected by summoning sickness.)",
            ["Forest", "Dryad"],
        ),
        (
            "00000000-0000-4000-8000-000000205302",
            "Cloak and Phaser",
            "{2}{B}",
            "Sorcery",
            "Create two 2/1 red Klingon Warrior creature tokens with haste.",
            ["Klingon", "Warrior"],
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": id, "name": name, "layout": "normal", "mana_cost": cost,
            "type_line": types, "keywords": [], "oracle_text": text
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
        assert_eq!(result.unwrap().abilities[0].tokens[0].subtypes, subtypes);
    }
}
