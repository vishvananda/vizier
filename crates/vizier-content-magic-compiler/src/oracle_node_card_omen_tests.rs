use oracle_ir_grammar::model::ir;
use vizier_rules::{
    DecisionKind, ObjectMeasure, ObjectNumber, ObjectReduction, Operation, ProposalKind,
};

const TEXT: &str = "At the beginning of your end step, you may reveal the top card of your library. If you do, each opponent loses life equal to that card's mana value.";

fn source() -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "id": "2bff6e03-b6af-4f54-b365-9a6db2dbb595",
        "oracle_id": "dc1711cf-c62b-436b-ba35-56bef8ef14d0",
        "name": "Baneful Omen", "layout": "normal", "mana_cost": "{4}{B}{B}{B}",
        "type_line": "Enchantment", "oracle_text": TEXT, "keywords": [],
        "colors": ["B"], "color_identity": ["B"], "games": ["paper", "mtgo"],
        "set": "roe", "collector_number": "96",
        "scryfall_uri": "https://scryfall.com/card/roe/96/baneful-omen"
    }))
    .unwrap()
}

fn visit<'a>(ops: &'a [Operation], out: &mut Vec<&'a Operation>) {
    for op in ops {
        out.push(op);
        match op {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                visit(then_operations, out);
                visit(else_operations, out);
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                visit(operations, out);
            }
            _ => {}
        }
    }
}

fn paid_branch(ops: &[Operation]) -> Option<&[Operation]> {
    for (i, op) in ops.iter().enumerate() {
        if let Operation::Choose {
            out,
            kind: DecisionKind::Boolean,
            ..
        } = op
        {
            for following in &ops[i + 1..] {
                if let Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                } = following
                    && condition == out
                    && else_operations.is_empty()
                {
                    return Some(then_operations);
                }
            }
        }
        match op {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                if let Some(branch) =
                    paid_branch(then_operations).or_else(|| paid_branch(else_operations))
                {
                    return Some(branch);
                }
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                if let Some(branch) = paid_branch(operations) {
                    return Some(branch);
                }
            }
            _ => {}
        }
    }
    None
}

#[test]
fn omen_compiles_admits_and_guards_the_revealed_operand() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source(), &rules);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source())
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(
        card.abilities[0].spec.trigger.as_ref().unwrap().step,
        Some(crate::TriggerStep::End)
    );
    let program = &card.abilities[0].program;
    let branch =
        paid_branch(&program.operations).expect("boolean payment controls an empty decline branch");
    let mut ops = Vec::new();
    visit(branch, &mut ops);
    let (reveal_at, revealed) = ops
        .iter()
        .enumerate()
        .find_map(|(i, op)| match op {
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs,
            } => inputs.first().map(|r| (i, *r)),
            _ => None,
        })
        .expect("paid reveal");
    let (value_at, value) = ops
        .iter()
        .enumerate()
        .find_map(|(i, op)| match op {
            Operation::AggregateObjects {
                out,
                objects,
                measure: ObjectMeasure::Number(ObjectNumber::ManaValue),
                reduction: ObjectReduction::Sum,
                maximum: 1,
            } if *objects == revealed => Some((i, *out)),
            _ => None,
        })
        .expect("mana value of the revealed object set");
    let nonnegative = ops
        .iter()
        .find_map(|op| match op {
            Operation::CheckedSubtractFloorZero { out, left, right }
                if *left == value
                    && ops.iter().any(
                        |op| matches!(op, Operation::ConstInt { out, value: 0 } if out == right),
                    ) =>
            {
                Some(*out)
            }
            _ => None,
        })
        .unwrap_or(value);
    let negative = ops
        .iter()
        .find_map(|op| match op {
            Operation::CheckedNegate { out, input } if *input == nonnegative => Some(*out),
            _ => None,
        })
        .expect("loss negates that value");
    let life_at = ops
        .iter()
        .enumerate()
        .find_map(|(i, op)| match op {
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            } if inputs.get(1) == Some(&negative) => Some(i),
            _ => None,
        })
        .expect("life change consumes that value");
    assert!(reveal_at < value_at && value_at < life_at);
    assert!(ops.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::PlayersAreOpponents,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), TEXT);
}

#[test]
fn omen_refuses_unbound_and_intervening_operands() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let faces = super::super::source_faces(&source(), crate::Layout::Normal).unwrap();
    let reading = grammar.read(&faces[0]).unwrap();
    let original = reading.card;
    let mut variants = Vec::new();
    for control in 0..5 {
        let mut card = original.clone();
        let ir::Ability::Triggered { body, .. } = &mut card.abilities[0] else {
            panic!("trigger")
        };
        match control {
            0 | 1 => {
                let ir::Instruction::If { then, .. } = &mut body.instructions[1] else {
                    panic!("payment guard")
                };
                let ir::Instruction::Effect {
                    operation:
                        ir::Operation::LoseLife {
                            amount: ir::Expr::ObjectProperty { object, .. },
                            ..
                        },
                    ..
                } = &mut then.instructions[0]
                else {
                    panic!("mana value")
                };
                let ir::ObjectRef::Query { objects, index } = object else {
                    panic!("library query")
                };
                if control == 0 {
                    *index = 1;
                } else {
                    let ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Players { players, .. },
                        ..
                    } = objects.as_mut()
                    else {
                        panic!("library zone")
                    };
                    *players = ir::PlayerSet::One(ir::PlayerRef::Active);
                }
            }
            2 => {
                let ir::Instruction::Effect {
                    operation: ir::Operation::PayCost { optional, .. },
                    ..
                } = &mut body.instructions[0]
                else {
                    panic!("payment")
                };
                *optional = false;
            }
            3 => {
                let ir::Instruction::If { then, .. } = &body.instructions[1] else {
                    panic!("payment guard")
                };
                let effect = then.instructions[0].clone();
                body.instructions.insert(1, effect);
            }
            4 => {
                let ir::Instruction::If { then, .. } = &mut body.instructions[1] else {
                    panic!("payment guard")
                };
                let effect = then.instructions[0].clone();
                then.instructions.insert(0, effect);
            }
            _ => unreachable!(),
        }
        variants.push((control, card));
    }
    let rules = crate::default_ruleset().unwrap();
    for (label, card) in variants {
        let mut links = crate::oracle_node::LinkInputs::default();
        links.read_face(&card.abilities);
        assert!(
            crate::oracle_node::lower_printed(
                0,
                &card.abilities[0],
                &card,
                Some(&rules),
                None,
                &mut links
            )
            .is_err(),
            "{label}"
        );
    }
}
