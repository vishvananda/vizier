//! Tests of decisions within a sequence (rules 608.2c, 608.2d, 118.12).

use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Sequence Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
        "power": "1",
        "toughness": "1",
    }))
    .expect("card source")
}

/// Scry and surveil bind their count and destination to the reorder action.
#[test]
fn scry_in_a_sequence_stages_reordering() {
    use vizier_rules::{ActionKind, Operation, RegionKind};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, count, destination) in [
        (
            "Instant",
            "Destroy target creature. Surveil 1.",
            1,
            RegionKind::Graveyard,
        ),
        (
            "Sorcery",
            "Scry 2, then draw a card.",
            2,
            RegionKind::Library,
        ),
        ("Sorcery", "Draw a card. Scry 2.", 2, RegionKind::Library),
        (
            "Instant",
            "Target creature gets +1/+0 and gains first strike until end of turn. Scry 1.",
            1,
            RegionKind::Library,
        ),
    ] {
        let card = compiler.compile(&source(type_line, text), &rules).unwrap();
        let program = &card.abilities[0].program;
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    inputs,
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .expect(text);
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == inputs[2] && *value == count)), "{text}");
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ResolveRegion { out, kind, .. } if *out == inputs[3] && *kind == destination)), "{text}");
        assert!(vizier_content_magic::sequence_staging::stages_scry_in_sequence(program));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn sequence_conditional_scry_stages_the_typed_branches() {
    use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, QueryKind};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, query, draw_before) in [
        (
            "Draw three cards.\nAdamant — If at least three blue mana was spent to cast this spell, scry 3.",
            QueryKind::SpellManaSpent,
            true,
        ),
        (
            "Draw three cards.\nAddendum — If you cast this spell during your main phase, instead scry 3, then draw three cards.",
            QueryKind::SpellCastDuringOwnMainPhase,
            false,
        ),
    ] {
        let input = source("Instant", text);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::Query { kind, .. } if *kind == query))
        );
        let branch_index = program
            .operations
            .iter()
            .position(|op| matches!(op, Operation::If { .. }))
            .unwrap();
        let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &program.operations[branch_index]
        else {
            unreachable!()
        };
        let reorder = then_operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::ReorderRegionTop,
                        ..
                    }
                )
            })
            .unwrap();
        let draw = |op: &Operation| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
        };
        if draw_before {
            assert!(program.operations[..branch_index].iter().any(draw));
            assert!(else_operations.is_empty());
        } else {
            assert!(then_operations[reorder + 1..].iter().any(draw));
            assert!(else_operations.iter().any(draw));
        }
        assert!(vizier_content_magic::sequence_staging::stages_scry_in_sequence(program));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let definition = &catalog.abilities[0];
        let decoded = catalog
            .program(definition.programs.resolution.unwrap())
            .unwrap();
        assert!(vizier_content_magic::sequence_staging::stages_scry_in_sequence(decoded));
    }
}

#[test]
fn sequence_conditional_scry_waits_again_for_a_discard() {
    // The scry waits once. The discard waits once in each arm.
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source(
        "Instant",
        "Draw three cards.\nAddendum — If you cast this spell during your main phase, instead scry 3, then draw three cards. Then discard a card.",
    );
    let (_, result) = compiler.compile_with_path(&input, &rules);
    let program = &result.unwrap().abilities[0].program;
    assert!(vizier_rules::choice_prefix::staged_sequence(program));
    assert_eq!(
        vizier_rules::choice_prefix::waiting_positions(program).map(|waits| waits.len()),
        Some(3)
    );
}

#[test]
fn sequence_captured_payment_discard_keeps_draw_and_trigger_binding() {
    use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source(
        "Creature — Wizard",
        "Opus — Whenever you cast an instant or sorcery spell, draw a card. Then discard a card unless five or more mana was spent to cast that spell.",
    );
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::SpellManaSpent].as_slice())
    );
    let program = &ability.program;
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert_eq!(program.parameters[0].value_type, ValueType::Int);
    assert!(super::sequence::captured_payment_discard(
        program,
        program.parameters[0]
    ));
    assert!(matches!(
        program.operations[1],
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    ));
    let mut changed = program.clone();
    changed.parameters.swap(0, 1);
    assert!(!super::sequence::captured_payment_discard(
        &changed,
        changed.parameters[0]
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let definition = &catalog.abilities[0];
    assert_eq!(
        definition.trigger.as_ref().unwrap().captures,
        [crate::TriggerCapture::SpellManaSpent]
    );
    let decoded = catalog
        .program(definition.programs.resolution.unwrap())
        .unwrap();
    assert!(super::sequence::captured_payment_discard(
        decoded,
        decoded.parameters[0]
    ));
}

#[test]
fn sequence_target_move_then_surveil_uses_staged_relocation() {
    use vizier_rules::{ActionKind, Operation};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Return target nonland permanent to its owner's hand. Surveil 1.",
        "Return target creature to its owner's hand. Surveil 1.",
    ] {
        let input = source("Instant", text);
        let (path, card) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        let program = &ability.program;
        let Some(Operation::ValidateTarget { target, .. }) = program.operations.first() else {
            panic!("missing target validation: {program:?}");
        };
        let Some(Operation::ApplyAction {
            inputs: relocation, ..
        }) = program.operations.iter().find(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RelocateObject,
                    ..
                }
            )
        })
        else {
            panic!("missing relocation: {program:?}");
        };
        assert_eq!(relocation[0], *target);
        let Some(Operation::ApplyAction {
            inputs: reorder, ..
        }) = program.operations.iter().find(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            )
        })
        else {
            panic!("missing reorder: {program:?}");
        };
        assert_eq!(reorder[0], relocation[2]);
        assert!(vizier_content_magic::sequence_staging::stages_scry_in_sequence(program));
        assert!(vizier_content_magic::split_trailing_surveil(program).is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn sequence_target_move_surveil_and_discard_wait_in_turn() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source(
        "Instant",
        "Return target creature to its owner's hand. Surveil 1. Draw a card, then discard a card.",
    );
    let (_, result) = compiler.compile_with_path(&input, &rules);
    let program = &result.unwrap().abilities[0].program;
    assert_eq!(
        vizier_rules::choice_prefix::waiting_positions(program).map(|waits| waits.len()),
        Some(2)
    );
}

/// Draw, then discard chosen cards: the draw and the discard are the one
/// action the engine resumes after the player's choice.
#[test]
fn draw_then_discard_stages_the_decision() {
    use vizier_rules::{ActionKind, Operation};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (type_line, text, drawn, discarded) in [
        ("Sorcery", "Draw two cards, then discard a card.", 2, 1),
        ("Instant", "Draw three cards, then discard a card.", 3, 1),
        ("Sorcery", "Draw four cards, then discard two cards.", 4, 2),
        ("Sorcery", "Draw a card, then discard a card.", 1, 1),
        ("Artifact", "{T}: Draw a card, then discard a card.", 1, 1),
        (
            "Artifact",
            "{1}{U}, {T}: Draw two cards, then discard two cards.",
            2,
            2,
        ),
        (
            "Creature — Human",
            "When this creature enters, draw a card, then discard a card.",
            1,
            1,
        ),
    ] {
        let card = compiler.compile(&source(type_line, text), &rules).unwrap();
        let program = &card.abilities[0].program;
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ApplyAction {
                    kind: ActionKind::DrawThenDiscardChosen,
                    inputs,
                    continuation_slot: Some(_),
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .expect(text);
        for (register, expected) in [(inputs[1], drawn), (inputs[2], discarded)] {
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == register && *value == expected)), "{text}");
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn sequence_color_draw_then_discard_keeps_the_unconditional_discard() {
    use vizier_rules::{ActionKind, Operation, QueryKind};
    let text = "Converge — Draw X cards, where X is the number of colors of mana spent to cast this spell. Then discard two cards.";
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source("Sorcery", text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    let operations = &ability.program.operations;
    let Some(Operation::Query {
        out: colors,
        kind: QueryKind::SpellManaColorsSpent,
        inputs,
    }) = operations.iter().find(|op| {
        matches!(
            op,
            Operation::Query {
                kind: QueryKind::SpellManaColorsSpent,
                ..
            }
        )
    })
    else {
        panic!("{operations:?}")
    };
    assert!(inputs.is_empty());
    let Some(Operation::ApplyAction {
        inputs,
        continuation_slot: Some(0),
        kind: ActionKind::DrawThenDiscardChosen,
        ..
    }) = operations.iter().find(|op| {
        matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::DrawThenDiscardChosen,
                ..
            }
        )
    })
    else {
        panic!("{operations:?}")
    };
    let [_, draw, discard, conditional] = inputs.as_slice() else {
        panic!("{inputs:?}")
    };
    assert_eq!(draw, colors);
    assert!(
        operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 2 } if out == discard))
    );
    assert!(
        operations.iter().any(
            |op| matches!(op, Operation::ConstBool { out, value: false } if out == conditional)
        )
    );
}

#[test]
fn sequence_color_draw_then_discard_rejects_other_operands() {
    use oracle_ir_grammar::model::ir;
    let draw = |amount| ir::Instruction::Effect {
        result: ir::ResultId(1),
        operation: ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount,
        },
    };
    let discard = |players, amount, random| ir::Instruction::Effect {
        result: ir::ResultId(2),
        operation: ir::Operation::Discard {
            players,
            amount,
            random,
        },
    };
    let colors = ir::Expr::ManaSpent {
        object: ir::ObjectRef::Source,
        filter: ir::SpentManaFilter {
            colors: None,
            snow: false,
        },
        aggregation: ir::SpentManaAggregation::DistinctColors,
    };
    let controller = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let pair = |amount, player, count, random| vec![draw(amount), discard(player, count, random)];
    assert!(
        super::sequence::color_draw_then_discard(&pair(
            colors.clone(),
            controller.clone(),
            ir::Expr::Constant(2),
            false
        ))
        .is_some()
    );
    for instructions in [
        pair(
            ir::Expr::Constant(2),
            controller.clone(),
            ir::Expr::Constant(2),
            false,
        ),
        pair(
            colors.clone(),
            ir::PlayerSet::All,
            ir::Expr::Constant(2),
            false,
        ),
        pair(
            colors.clone(),
            controller.clone(),
            ir::Expr::Constant(0),
            false,
        ),
        pair(colors, controller, ir::Expr::Constant(2), true),
    ] {
        assert!(super::sequence::color_draw_then_discard(&instructions).is_none());
    }
}

#[test]
fn sequence_proliferate_then_draw_is_one_resumable_decision() {
    use vizier_rules::{Operation, ProposalKind};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for count in ["a card", "three cards"] {
        let text = format!("Proliferate. Draw {count}.");
        let (path, card) = compiler.compile_with_path(&source("Sorcery", &text), &rules);
        assert_eq!(path, super::CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.targets.is_empty());
        let program = &ability.program;
        assert!(
            vizier_rules::choice_prefix::staged_sequence(program),
            "{program:?}"
        );
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                ))
                .count(),
            1
        );
    }
}

#[test]
fn sequence_draw_before_proliferate_uses_the_node_path() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, card) =
        compiler.compile_with_path(&source("Sorcery", "Draw three cards. Proliferate."), &rules);
    assert_eq!(path, super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(vizier_rules::choice_prefix::staged_sequence(
        &card.abilities[0].program
    ));
}

/// A trigger's optional payment and the effect it enables: the program is
/// the effect, and the catalog carries the payment.
#[test]
fn optional_trigger_payment_retains_program_and_payment() {
    use crate::{ManaKind, ManaSymbol, ResolutionPaymentCostSpec, ResolutionPaymentOutcome};
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let ruleset = default_ruleset().expect("ruleset");
    let compiler = OracleGrammarCompiler::shared().expect("grammar");
    for (type_line, text, cost, outcome, proposal) in [
        (
            "Enchantment",
            "Whenever you cast a spell, you may pay {2}. If you do, draw a card.",
            vec![ManaSymbol::Generic(2)],
            ResolutionPaymentOutcome::Paid,
            Some(ProposalKind::Draw),
        ),
        (
            "Enchantment",
            "Whenever you cast a spell, you may pay {1}. If you do, you gain 1 life.",
            vec![ManaSymbol::Generic(1)],
            ResolutionPaymentOutcome::Paid,
            Some(ProposalKind::LifeChange),
        ),
        (
            "Enchantment",
            "Whenever you cast a spell, you may pay {1}{U}. If you do, draw a card.",
            vec![ManaSymbol::Generic(1), ManaSymbol::Kind(ManaKind::Blue)],
            ResolutionPaymentOutcome::Paid,
            Some(ProposalKind::Draw),
        ),
        (
            "Creature — Bear",
            "At the beginning of your upkeep, sacrifice this creature unless you pay {U}.",
            vec![ManaSymbol::Kind(ManaKind::Blue)],
            ResolutionPaymentOutcome::Declined,
            None,
        ),
        (
            "Creature — Horror",
            "At the beginning of your upkeep, sacrifice this creature unless you discard a card.",
            vec![],
            ResolutionPaymentOutcome::Declined,
            None,
        ),
        (
            "Creature — Elemental",
            "At the beginning of your upkeep, this creature deals 8 damage to you unless you pay {G}{G}{G}{G}.",
            vec![ManaSymbol::Kind(ManaKind::Green); 4],
            ResolutionPaymentOutcome::Declined,
            Some(ProposalKind::Damage),
        ),
    ] {
        let source = source(type_line, text);
        let node = compiler.compile(&source, &ruleset).expect("node lowering");
        let ability = &node.abilities[0];
        assert_eq!(
            ability.program.kind,
            vizier_rules::ProgramKind::TriggerResolution
        );
        let payment = ability.spec.resolution_payment.as_ref().expect(text);
        assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
        assert_eq!(payment.effect_on, outcome);
        if cost.is_empty() {
            assert_eq!(
                payment.cost,
                ResolutionPaymentCostSpec::DiscardCards { count: 1 }
            );
        } else {
            assert!(
                matches!(&payment.cost, ResolutionPaymentCostSpec::Fixed(actual) if actual.symbols == cost),
                "{text}"
            );
        }
        assert!(ability.spec.trigger.is_some(), "{text}");
        if let Some(kind) = proposal {
            assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: actual, .. } if *actual == kind)), "{text}");
        } else {
            assert!(
                ability.program.operations.iter().any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::SacrificeObject,
                        ..
                    }
                )),
                "{text}"
            );
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// A trigger's optional search for a basic land card: the program is the
/// search and the shuffle, and the catalog's resolution choice names the
/// basic lands the player may find.
#[test]
fn optional_basic_land_search_retains_choice_and_shuffle() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiler = OracleGrammarCompiler::shared().expect("grammar");
    let text = "When this creature enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle.";
    let source = source("Creature — Elf", text);
    let node = compiler.compile(&source, &ruleset).expect("node lowering");
    let ability = &node.abilities[0];
    assert_eq!(
        ability.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, true)
    );
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types: vec![crate::PermanentType::Land],
            required_supertypes: vec!["Basic".into()],
            required_subtypes: vec![],
        }
    );
    for kind in [
        vizier_rules::ActionKind::SearchRegion,
        vizier_rules::ActionKind::ShuffleLibrary,
    ] {
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction { kind: actual, .. } if *actual == kind)));
    }
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// One AST ability owns both clauses. The display preserves the line break
/// and the program keeps the draw after the targeted effect (rule 608.2c).
#[test]
fn one_spell_can_own_multiple_printed_clauses() {
    let text = "Target player gains 4 life.\nDraw a card.";
    let source = source("Sorcery", text);
    let ruleset = default_ruleset().expect("ruleset");
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &ruleset)
        .unwrap();
    let [spell] = card.abilities.as_slice() else {
        panic!("one spell");
    };
    assert_eq!(spell.source, text);
    assert_eq!(spell.ordinal, 0);
    assert_eq!(spell.spec.targets.len(), 1);
    let proposals: Vec<_> = spell
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let vizier_rules::Operation::ProposeEvent { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        proposals,
        [
            vizier_rules::ProposalKind::LifeChange,
            vizier_rules::ProposalKind::Draw
        ]
    );
}

#[test]
fn hand_counts_use_the_bound_region_query() {
    let cases = &[
        (
            "Instant",
            "Draw a card, then you gain life equal to the number of cards in your hand.",
        ),
        (
            "Artifact",
            "At the beginning of your upkeep, you gain X life, where X is the number of cards in your hand minus 4.",
        ),
    ];
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in cases {
        let card = compiler.compile(&source(type_line, text), &rules).unwrap();
        let program = &card.abilities[0].program;
        assert!(
            program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::PlayerHandSize,
                    ..
                }
            )),
            "{text}"
        );
        assert!(
            program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::LifeChange,
                    ..
                }
            )),
            "{text}"
        );
    }
}

#[test]
fn graveyard_counts_filter_the_bound_region_before_applying_the_amount() {
    use vizier_content_magic::RegionCardType;
    use vizier_rules::{
        ObjectPredicate, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
    };
    let creature = crate::PermanentType::Creature.runtime_bit();
    let spells = RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit();
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, all, types, action) in [
        (
            "You gain life equal to the number of creature cards in all graveyards.",
            true,
            creature,
            ProposalKind::LifeChange,
        ),
        (
            "Draw cards equal to the number of instant and sorcery cards in your graveyard.",
            false,
            spells,
            ProposalKind::Draw,
        ),
        (
            "You gain life equal to the number of creature cards in your graveyard.",
            false,
            creature,
            ProposalKind::LifeChange,
        ),
    ] {
        let (path, card) = compiler.compile_with_path(&source("Sorcery", text), &rules);
        assert_eq!(path, super::CompilePath::Node);
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        let [controller] = program.parameters.as_slice() else {
            panic!("{text}")
        };
        let [
            region,
            Operation::Select {
                out: candidates,
                selector,
                inputs: domain,
                ..
            },
            Operation::SelectMatching {
                out: set,
                objects,
                predicate: ObjectPredicate::CardTypes(mask),
                inputs: filter,
                ..
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs,
            },
            Operation::ProposeEvent {
                kind,
                inputs: changes,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("{text}: {program:?}")
        };
        if all {
            assert!(
                matches!(region,Operation::Select {out,selector: SelectorKind::PlayersInTurnOrder,inputs,..}
                if inputs.is_empty() && domain == &[*out])
            );
            assert_eq!(*selector, SelectorKind::ObjectsInGraveyardsOfPlayers);
        } else {
            assert!(
                matches!(region,Operation::ResolveRegion {out,kind: RegionKind::Graveyard, owner: Some(player)}
                if player == controller && domain == &[*out])
            );
            assert_eq!(*selector, SelectorKind::ObjectsInRegion);
        }
        assert_eq!(objects, candidates);
        assert_eq!(*mask, types);
        assert!(filter.is_empty());
        assert_eq!(inputs, &[*set]);
        assert_eq!(*kind, action);
        assert_eq!(changes, &[*controller, *count]);
    }
}

/// A resolving instruction can count the cards of a hidden zone that match a
/// filter. A static value cannot, because a view computes it again without
/// those cards (rules 401.2 and 402.3).
#[test]
fn a_count_does_not_inspect_hidden_card_types() {
    use vizier_rules::{
        ObjectPredicate, Operation, ProposalKind, QueryKind, RegionKind, SelectorKind,
    };
    let creature = crate::PermanentType::Creature.runtime_bit();
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (zone, kind) in [("hand", RegionKind::Hand), ("library", RegionKind::Library)] {
        let text = format!("You gain life equal to the number of creature cards in your {zone}.");
        let (path, card) = compiler.compile_with_path(&source("Instant", &text), &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let program = &card.unwrap().abilities[0].program;
        let [controller] = program.parameters.as_slice() else {
            panic!("{text}: {program:?}")
        };
        let [
            Operation::ResolveRegion {
                out: region,
                kind: resolved,
                owner: Some(owner),
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: domain,
                ..
            },
            Operation::SelectMatching {
                out: set,
                objects,
                predicate: ObjectPredicate::CardTypes(mask),
                inputs: filter,
                ..
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: changes,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!("{text}: {program:?}")
        };
        assert_eq!((*resolved, owner), (kind, controller), "{text}");
        assert_eq!(domain, &[*region], "{text}");
        assert_eq!(objects, candidates, "{text}");
        assert_eq!(*mask, creature, "{text}");
        assert!(filter.is_empty(), "{text}");
        assert_eq!(inputs, &[*set], "{text}");
        assert_eq!(changes, &[*controller, *count], "{text}");
        let text = format!("This creature gets +1/+1 for each creature card in your {zone}.");
        let audit = super::tests::audit("Creature \u{2014} Bear", &text);
        assert!(
            audit[0].refusals.iter().any(|r| r.capability
                == super::NodeCapability::Engine(
                    "count of the hidden cards that a filter describes"
                )),
            "{text}: {audit:?}"
        );
    }
}

#[test]
fn a_graveyard_exile_moves_the_target_players_cards_in_one_batch() {
    use vizier_rules::{Operation, ProposalKind, RegionKind};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in [
        (
            "Artifact",
            "{T}, Sacrifice this artifact: Exile target player's graveyard.",
        ),
        (
            "Creature — Spirit Cleric",
            "Sacrifice this creature: Exile target player's graveyard.",
        ),
    ] {
        let card = compiler.compile(&source(type_line, text), &rules).unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        let program = &ability.program;
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ResolveRegion {
                kind: RegionKind::Graveyard,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ResolveRegion {
                kind: RegionKind::Exile,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op, Operation::Simultaneous { operations, .. }
            if operations.iter().any(|op| matches!(op, Operation::ForEach { operations, .. }
                if operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. })))))));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn a_trigger_can_pay_a_fixed_positive_amount_of_life() {
    let ruleset = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever you cast a spell, you may pay 2 life. If you do, draw a card.";
    let card = source("Enchantment", text);
    let (path, node) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::Life { amount: 2 }
    );
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
}

#[test]
fn a_trigger_can_pay_fixed_positive_energy() {
    let ruleset = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever you cast a spell, you may pay {E}{E}. If you do, draw a card.";
    let card = source("Enchantment", text);
    let (path, node) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::FixedPlayerCounters {
            counter: crate::CounterKind::Energy,
            amount: 2,
        }
    );
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn turn_player_can_pay_for_a_triggered_effect() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "At the beginning of each player's upkeep, that player may pay {1}. If they do, you gain 1 life.";
    let card = source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::ActivePlayer);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn spell_caster_can_pay_for_their_own_triggered_draw() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever a player casts a spell, that player may pay {2}. If the player does, they draw a card.";
    let card = source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    let ability = &node.abilities[0];
    let payment = ability.spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::SpellCaster][..])
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    vizier_content_magic::catalog_ability_shapes(&catalog).unwrap();
    let mut wrong_payer = catalog.clone();
    wrong_payer.abilities[0]
        .resolution_payment
        .as_mut()
        .unwrap()
        .payer = crate::TriggerPlayer::AbilityController;
    assert!(vizier_content_magic::catalog_ability_shapes(&wrong_payer).is_err());
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn opposing_creature_caster_may_pay_to_avoid_life_loss() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever an opponent casts a creature spell, that player loses 2 life unless they pay {2}.";
    let card = source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(
        node.abilities[0].trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::SpellCaster][..])
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut wrong_payer = catalog.clone();
    wrong_payer.abilities[0]
        .resolution_payment
        .as_mut()
        .unwrap()
        .payer = crate::TriggerPlayer::AbilityController;
    assert!(vizier_content_magic::catalog_ability_shapes(&wrong_payer).is_err());
    let mut wrong_scope = catalog.clone();
    wrong_scope.abilities[0]
        .trigger
        .as_mut()
        .unwrap()
        .controller_scope = crate::TriggerControllerScope::Any;
    assert!(vizier_content_magic::catalog_ability_shapes(&wrong_scope).is_err());
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn opposing_creature_caster_may_pay_to_avoid_source_damage() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever an opponent casts a creature spell, this enchantment deals 2 damage to that player unless they pay {2}.";
    let card = source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::SubjectController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn a_trigger_can_pay_fixed_source_counters() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "At the beginning of your upkeep, you may remove two vitality counters from this enchantment. If you do, you gain 3 life.";
    let card = source("Enchantment", text);
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let node = result.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::SourceCounters {
            counter: crate::CounterKind::Vitality,
            amount: crate::ResolutionNumberExpression::Constant(2)
        }
    );
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    assert!(
        node.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::LifeChange,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn source_counter_payment_requires_exact_source_and_positive_count() {
    use oracle_ir_grammar::model::ir;
    let removal = ir::CounterRemoval {
        player: ir::PlayerRef::AbilityController,
        recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        kind: Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1)),
        amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))),
        selection: None,
    };
    let mut zero = removal.clone();
    zero.amount = ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(0)));
    let mut variable = removal.clone();
    variable.amount = ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::AnnouncedX));
    let mut other = removal.clone();
    other.recipients = ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Candidate));
    let mut unnamed = removal.clone();
    unnamed.kind = None;
    for removals in [
        vec![zero],
        vec![variable],
        vec![other],
        vec![unnamed],
        vec![removal.clone(), removal],
    ] {
        let part = ir::CostPart::RemoveCounters {
            removals: removals.clone(),
        };
        assert!(
            super::cost::lower_counters(&mut super::context::Lowering::default(), &part, &removals)
                .is_err()
        );
    }
}

#[test]
fn a_trigger_is_stopped_by_removing_a_source_counter() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Enchantment",
        "At the beginning of your upkeep, sacrifice this enchantment unless you remove a charge counter from it.",
    );
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
}

#[test]
fn a_trigger_can_decline_fixed_energy_payment_to_run_its_effect() {
    let ruleset = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever you cast a spell, sacrifice this enchantment unless you pay {E}{E}.";
    let card = source("Enchantment", text);
    let (path, node) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    let node = node.unwrap();
    let payment = node.abilities[0].spec.resolution_payment.as_ref().unwrap();
    assert_eq!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::FixedPlayerCounters {
            counter: crate::CounterKind::Energy,
            amount: 2,
        }
    );
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
}

#[test]
fn resolution_sacrifice_binds_the_controllers_land_to_the_payment() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Creature — Frog Beast",
        "When this creature enters, you may sacrifice a land. If you do, draw a card.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let payment = card.abilities[0]
        .spec
        .trigger
        .as_ref()
        .unwrap()
        .resolution_payment
        .as_ref()
        .unwrap();
    assert_eq!(payment.payer, crate::TriggerPlayer::AbilityController);
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Paid);
    let crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        destination: crate::AbilityZone::Graveyard,
        selection,
        mandatory: false,
        minimum: 1,
        maximum: 1,
        quantity_variable: 0,
        exact_source_counter: None,
    } = &payment.cost
    else {
        panic!("one optional sacrifice")
    };
    assert_eq!(selection.permanent_types, [crate::PermanentType::Land]);
    assert_eq!(
        selection.controller,
        Some(crate::TriggerPlayer::AbilityController)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn resolution_sacrifice_refuses_unrepresentable_selections() {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::ir;

    // Neither filter has an object predicate that a cost can evaluate.
    for filter in [
        Filter::AnyOf(Vec::new()),
        Filter::SameObject(ir::ObjectRef::EventSubject),
    ] {
        let part = ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        };
        let ir::CostPart::Sacrifice { objects, choose } = &part else {
            unreachable!()
        };
        let mut lowering = super::context::Lowering::default();
        assert!(
            super::cost::resolution_sacrifice(&mut lowering, &part, objects, choose.as_ref())
                .is_err()
        );
    }
}

#[test]
fn resolution_sacrifice_unless_preserves_the_source_exclusion() {
    let rules = default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Creature — Demon",
        "When this creature enters, sacrifice it unless you sacrifice another creature.",
    );
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let spec = &card.abilities[0].spec;
    assert!(spec.resolution_payment.is_none());
    let sacrifice = spec.resolution_sacrifice.as_ref().unwrap();
    assert_eq!(sacrifice.minimum, 0);
    assert_eq!(
        sacrifice.effect_on,
        crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
    );
    assert!(sacrifice.exclude_source);
    assert_eq!(
        sacrifice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
}

/// A draw follows the payment as its own instruction, so the program pays in
/// its instructions (rules 118.12 and 608.2c).
#[test]
fn counter_unless_payment_keeps_independent_draw_riders() {
    use vizier_rules::{ActionKind, Operation, ProposalKind};
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    for (text, delayed) in [
        (
            "Counter target spell unless its controller pays {1}.\nDraw a card.",
            false,
        ),
        (
            "Counter target spell unless its controller pays {1}.\nDraw a card at the beginning of the next turn's upkeep.",
            true,
        ),
    ] {
        let (path, result) = compiler.compile_with_path(&source("Instant", text), &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert!(
            vizier_rules::choice_prefix::staged_sequence(program),
            "{program:?}"
        );
        let ops = &program.operations;
        assert!(ops.iter().all(|op| !matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                ..
            }
        )));
        let payment = ops
            .iter()
            .position(|op| matches!(op, Operation::PayCost { .. }))
            .unwrap();
        let rider = ops
            .iter()
            .position(|op| {
                if delayed {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram,
                            ..
                        }
                    )
                } else {
                    matches!(
                        op,
                        Operation::ProposeEvent {
                            kind: ProposalKind::Draw,
                            ..
                        }
                    )
                }
            })
            .unwrap();
        assert!(payment < rider);
        assert_eq!(card.abilities.len(), if delayed { 2 } else { 1 });
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn counter_payment_before_a_life_gain_is_paid_in_the_program() {
    use vizier_rules::{ActionKind, Operation};
    let text = "Counter target spell unless its controller pays {1}. You gain 1 life.";
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source("Instant", text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let program = &result.unwrap().abilities[0].program;
    assert!(vizier_rules::choice_prefix::staged_sequence(program));
    assert!(program.operations.iter().all(|op| !matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CounterTargetUnlessControllerPays,
            ..
        }
    )));
}

#[test]
fn counter_unless_payment_preserves_x_alternatives_and_unpaid_policy() {
    use vizier_rules::{ActionKind, Operation, ValueType};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, mana, text, x, flags) in [
        (
            "Instant",
            "{X}{U}",
            "Counter target spell unless its controller pays {X}.",
            true,
            false,
        ),
        (
            "Instant",
            "{X}{U}",
            "Counter target spell unless its controller pays {X}. If that player doesn't, they tap all lands with mana abilities they control and lose all unspent mana.",
            true,
            true,
        ),
        (
            "Creature — Wizard",
            "{1}{B}",
            "{1}{B}: Counter target black spell unless that spell's controller pays {B} or {3}.",
            false,
            false,
        ),
    ] {
        let mut source = super::tests::probe_source(kind, text);
        source.mana_cost = Some(mana.into());
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                let Operation::ApplyAction {
                    kind: ActionKind::CounterTargetUnlessControllerPays,
                    inputs,
                    ..
                } = op
                else {
                    return None;
                };
                Some(inputs)
            })
            .unwrap();
        assert_eq!(program.parameters.contains(&inputs[1]), x, "{text}");
        if x {
            assert_eq!(inputs[1].value_type, ValueType::Int);
        }
        for flag in &inputs[2..] {
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstBool { out, value } if out == flag && *value == flags)), "{text}");
        }
        if !x {
            let encoded =
                crate::CounterPaymentSpec::encode_mana_alternatives(crate::ManaColor::Black, 3)
                    .unwrap();
            assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == inputs[1] && *value == encoded)));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn counter_unless_x_without_an_announced_x_is_refused() {
    let audits = super::tests::audit(
        "Instant",
        "Counter target spell unless its controller pays {X}.",
    );
    assert!(
        audits[0]
            .refusals
            .iter()
            .any(|r| r.form == "Operation::PayCost"
                && r.capability
                    == super::NodeCapability::Engine("an X that this program does not hold")),
        "{audits:?}"
    );
}

#[test]
fn delve_counter_unless_x_keeps_keyword_and_announced_value() {
    use vizier_rules::{ActionKind, Operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut source = super::tests::probe_source(
        "Instant",
        "Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nCounter target spell unless its controller pays {X}.",
    );
    source.mana_cost = Some("{X}{U}{U}".into());
    source.keywords = vec!["Delve".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.card.keywords.iter().any(|keyword| keyword == "Delve"));
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::CounterTargetUnlessControllerPays,
                        ..
                    }
                )
            })
        })
        .unwrap();
    let inputs = ability
        .program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            Some(inputs)
        })
        .unwrap();
    assert!(ability.program.parameters.contains(&inputs[1]));
}

#[test]
fn sequence_exile_then_populate_retains_target_and_continuation() {
    use vizier_rules::{ActionKind, Operation};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source("Instant", "Exile target creature, then populate.");
    let (path, card) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    let program = &ability.program;
    assert!(
        vizier_rules::choice_prefix::staged_sequence(program),
        "{program:?}"
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::Populate,
            continuation_slot: Some(0),
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn sequence_populate_after_another_effect_is_staged() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Exile target creature, then populate. Draw a card.",
        "Exile up to one target creature, then populate.",
        "Return target creature to its owner's hand, then populate.",
        "Exile target artifact, then populate.",
    ] {
        let input = source("Instant", text);
        let (_, result) = compiler.compile_with_path(&input, &rules);
        let program = &result.expect(text).abilities[0].program;
        assert!(
            vizier_rules::choice_prefix::staged_sequence(program),
            "{text}"
        );
    }
}

#[test]
fn sequence_target_discard_then_controller_draw() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Target player discards a card. Draw a card.",
        "Target player discards a card. Draw two cards.",
    ] {
        let input = source("Sorcery", text);
        let (path, card) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let card = card.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(
            vizier_rules::choice_prefix::staged_sequence(&ability.program),
            "{:?}",
            ability.program
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn sequence_discard_resumes_before_next_upkeep_registration() {
    use vizier_rules::{Operation, ProposalKind};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source(
        "Sorcery",
        "Target player discards a card.\nDraw a card at the beginning of the next turn's upkeep.",
    );
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    let [spell, delayed] = card.abilities.as_slice() else {
        panic!("missing schedule")
    };
    assert!(delayed.program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    assert!(
        vizier_rules::choice_prefix::staged_sequence(&spell.program),
        "{:?}",
        spell.program
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn combat_pairs_and_counted_populate_keep_the_resolution_contract() {
    use vizier_rules::{ActionKind, Operation};
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let sources = include_str!("../../../../fixtures/cards/supported-playtest.jsonl");
    for (name, kind) in [
        ("False Orders", ActionKind::ReassignCombatBlocks),
        ("Sorrow's Path", ActionKind::ReassignCombatBlocks),
        ("General Jarkeld", ActionKind::ReassignCombatBlocks),
        ("Full Flowering", ActionKind::Populate),
    ] {
        let src: CardSource = sources
            .lines()
            .filter(|line| line.contains(name))
            .map(|line| serde_json::from_str::<CardSource>(line).unwrap())
            .find(|s| s.name == name)
            .unwrap();
        let (path, result) = compiler.compile_with_path(&src, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{name}: {:?}",
            compiler.audit_nodes(&src)
        );
        let card = result.unwrap();
        let primary = |card: &crate::CompiledCard| {
            card.abilities
                .iter()
                .position(|a| {
                    a.program.operations.iter().any(
                        |op| matches!(op,Operation::ApplyAction{kind: action,..} if *action==kind),
                    )
                })
                .unwrap()
        };
        let body = &card.abilities[primary(&card)];
        assert!(body.program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: action, .. } if *action == kind)));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn cast_mana_value_binds_the_event_caster_and_spell() {
    use vizier_rules::{Operation, ProposalKind, ValueType};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (text, expected_scope, damage) in [
        (
            "Whenever a player casts a spell with mana value 3 or less, this creature deals 2 damage to that player.",
            crate::TriggerControllerScope::Any,
            2,
        ),
        (
            "Whenever an opponent casts a spell with mana value 3 or less, this creature deals 1 damage to that player.",
            crate::TriggerControllerScope::OpponentOfSourceController,
            1,
        ),
    ] {
        let card = source("Creature — Elemental", text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, super::CompilePath::Node, "{result:?}");
        let node = result.unwrap();
        let ability = &node.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
        assert_eq!(trigger.subject, crate::TriggerSubject::Any);
        assert_eq!(trigger.controller_scope, expected_scope);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::Spell)
        );
        assert_eq!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::SpellManaValueAtMost(3))
        );
        assert_eq!(
            ability.trigger_captures.as_deref(),
            Some(&[crate::TriggerCapture::SpellCaster][..])
        );
        let [player] = ability.program.parameters.as_slice() else {
            panic!("{:?}", ability.program)
        };
        assert_eq!(player.value_type, ValueType::Player);
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstInt { out: amount, value },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs },
            Operation::Return,
        ] if *value == damage && inputs.as_slice() == [*player, *amount]));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        vizier_content_magic::catalog_ability_shapes(&catalog).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn modal_entry_or_attack_announces_independent_mode_targets() {
    use crate::TriggerEventKind;
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (count, options, bound) in [
        (
            "one",
            "• Target opponent loses 1 life.\n• You gain 2 life.",
            1,
        ),
        (
            "three",
            "• Target opponent loses 1 life.\n• You gain 2 life.\n• Draw a card.\n• Destroy target artifact.",
            3,
        ),
    ] {
        let text =
            format!("Whenever Sequence Probe enters or attacks, choose {count} —\n{options}");
        let input = source("Creature — Human", &text);
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {result:?}; {:?}",
            compiler.audit_nodes(&input)
        );
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 2);
        for (ability, event) in card.abilities.iter().zip([
            TriggerEventKind::ZoneChange,
            TriggerEventKind::AttackersDeclared,
        ]) {
            assert_eq!(ability.spec.trigger.as_ref().unwrap().event, event);
            assert_eq!(ability.trigger_captures.as_deref(), Some([].as_slice()));
            let choice = ability.spec.mode_choice.as_ref().unwrap();
            assert_eq!((choice.minimum, choice.maximum), (bound, bound));
            assert_eq!(choice.modes.len(), if bound == 1 { 2 } else { 4 });
            assert_eq!(choice.modes[0].targets.len(), 1);
            assert!(choice.modes[1].targets.is_empty());
            assert_eq!(ability.modes.len(), choice.modes.len());
            assert!(
                ability
                    .modes
                    .iter()
                    .all(|mode| mode.program.kind == vizier_rules::ProgramKind::TriggerResolution)
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn modal_entry_or_attack_printed_galadriel_uses_normal_node_path() {
    let input: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "d0c0a2ef-27b4-4186-8538-6ba5d35d85bb",
        "name": "Galadriel, Gift-Giver", "layout": "normal", "mana_cost": "{3}{G}{G}",
        "type_line": "Legendary Creature — Elf Noble", "power": "4", "toughness": "4",
        "oracle_text": "Whenever Galadriel enters or attacks, choose one —\n• Put a +1/+1 counter on another target creature.\n• Create a Food token. (It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\n• Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")"
    })).unwrap();
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{result:?}; {:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    for ability in &card.abilities {
        let choice = ability.spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        assert_eq!(choice.modes.len(), 3);
        assert_eq!(choice.modes[0].targets.len(), 1);
        assert_eq!(
            choice.modes[0].targets[0].predicate,
            super::bindings_tests::another_creature()
        );
        assert!(choice.modes[1].targets.is_empty());
        assert!(choice.modes[2].targets.is_empty());
        assert_eq!(ability.trigger_captures.as_deref(), Some([].as_slice()));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn modal_entry_or_attack_three_modes_bind_independent_operands() {
    let input = source(
        "Creature — Human",
        "Whenever Sequence Probe enters or attacks, choose three —\n• Target opponent discards two cards.\n• Sequence Probe deals 3 damage to any target.\n• Destroy target artifact or planeswalker.\n• Creatures you control gain menace and trample until end of turn.\n• Creatures you don't control get -1/-1 until end of turn.\n• Create two tapped Powerstone tokens.",
    );
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{result:?}; {:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    for ability in &card.abilities {
        let choice = ability.spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (3, 3));
        assert_eq!(choice.modes.len(), 6);
        assert_eq!(
            choice
                .modes
                .iter()
                .map(|m| m.targets.len())
                .collect::<Vec<_>>(),
            [1, 1, 1, 0, 0, 0]
        );
        assert_eq!(ability.modes.len(), 6);
        assert_eq!(ability.trigger_captures.as_deref(), Some([].as_slice()));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn sequence_trigger_counter_then_scry_uses_trigger_staging_metadata() {
    use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind};

    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let input = source(
        "Creature — Human",
        "Whenever you cast your second spell each turn, put a +1/+1 counter on this creature. Scry 1.",
    );
    let (path, card) = compiler.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    let counter = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            )
        })
        .unwrap();
    let scry = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            )
        })
        .unwrap();
    assert!(counter < scry);
    assert!(vizier_content_magic::sequence_staging::stages_scry_in_sequence(program));
    let mut spell_kind = program.clone();
    spell_kind.kind = ProgramKind::Resolution;
    assert!(!vizier_content_magic::sequence_staging::stages_scry_in_sequence(&spell_kind));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controller_looting_requires_the_entire_optional_program() {
    use vizier_content_magic::controller_draw_discard::is_program;
    use vizier_rules::Operation;
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let card = compiler.compile(&source("Creature — Human", "Whenever this creature deals combat damage to a player, you may draw a card. If you do, discard a card."), &rules).unwrap();
    let ability = &card.abilities[0];
    assert!(ability.trigger_optional);
    assert!(is_program(&ability.program));
    let mut changed = ability.program.clone();
    assert_eq!(changed.captures.len(), 1);
    changed.captures.clear();
    assert!(!is_program(&changed));
    changed = ability.program.clone();
    let Operation::ConstBool { value, .. } = &mut changed.operations[3] else {
        panic!("discard restriction")
    };
    *value = true;
    assert!(!is_program(&changed));
    changed = ability.program.clone();
    let Operation::ApplyAction { inputs, .. } = &mut changed.operations[4] else {
        panic!("draw and discard")
    };
    inputs.swap(1, 2);
    assert!(!is_program(&changed));
    changed = ability.program.clone();
    changed.operations.push(Operation::Return);
    assert!(!is_program(&changed));
}

#[test]
fn player_draw_and_discard_share_one_announced_parameter() {
    use vizier_rules::{ActionKind, Operation, ValueType};
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let card = compiler
        .compile(
            &source(
                "Creature — Wizard",
                "{T}: Target player draws two cards, then discards two cards.",
            ),
            &rules,
        )
        .unwrap();
    let program = &card.abilities[0].program;
    let [player] = program.parameters.as_slice() else {
        panic!("one announced player")
    };
    assert_eq!(player.value_type, ValueType::Player);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                Operation::ApplyAction {
                    kind: ActionKind::DrawThenDiscardChosen, inputs, continuation_slot: Some(0), ..
                } if inputs.first() == Some(player)
            ))
    );
}

#[test]
fn opponent_drain_binds_only_the_corresponding_life_loss() {
    use super::sequence::opponent_drain;
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation};

    let text = "Each opponent loses 3 life. You gain life equal to the life lost this way.";
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source("Sorcery", text), &default_ruleset().unwrap())
        .unwrap();
    let actions = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ApplyAction { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(actions, [ActionKind::DrainOpponentLife]);

    let pair = |recipient: &str, receipt: u32| {
        serde_json::from_value::<Vec<ir::Instruction>>(serde_json::json!([
            {"kind":"Effect", "args":{"result":4, "operation":{"kind":"LoseLife","args":{
                "amount":{"kind":"Constant", "args":3},
                "players":{"kind":recipient,"args":{"kind":"AbilityController"}}
            }}}},
            {"kind":"Effect", "args":{"result":5, "operation":{"kind":"GainLife","args":{
                "amount":{"kind":"Performed","args":receipt},
                "players":{"kind":"One","args":{"kind":"AbilityController"}}
            }}}}
        ]))
        .unwrap()
    };
    let mut full = pair("OpponentsOf", 4);
    assert!(matches!(opponent_drain(&full), Some(ir::Expr::Constant(3))));
    assert!(opponent_drain(&pair("OpponentsOf", 3)).is_none());
    assert!(opponent_drain(&pair("One", 4)).is_none());
    full.reverse();
    assert!(opponent_drain(&full).is_none());
}

#[test]
fn controller_discard_before_draw_is_staged() {
    let rules = default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let card = compiler
        .compile(
            &source("Sorcery", "Discard a card, then draw two cards."),
            &rules,
        )
        .unwrap();
    let program = &card.abilities[0].program;
    assert!(
        vizier_rules::choice_prefix::staged_sequence(program),
        "{program:?}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
