//! Clashing resolves the shared choice before testing the win.
//! A tie skips the win branch exactly as a loss does.
use super::{
    bindings::{Extent, Scope},
    context::{Lowered, Lowering, NodeCapability},
};
use ir::{Operation, PlayerRef::AbilityController, PlayerSet};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CLASH_WIN_CAPTURE, CaptureKind, CaptureSpec, Operation as Op, ValueType,
};

/// The controller clashes, and the two printed outcomes. The opponent is one
/// that the controller chooses (rule 701.30b), or the named one.
fn outcomes(operation: &Operation) -> Option<(Option<&ir::PlayerRef>, &ir::Program, &ir::Program)> {
    let Operation::Clash {
        actor: PlayerSet::One(AbilityController),
        opponents,
        won,
        lost,
    } = operation
    else {
        return None;
    };
    let opponent = if let PlayerSet::OpponentsOf(AbilityController) = opponents {
        None
    } else if let PlayerSet::One(defender @ ir::PlayerRef::DefendingPlayerOf(..)) = opponents {
        Some(defender)
    } else {
        return None;
    };
    let ([won], [lost]) = (won.as_slice(), lost.as_slice()) else {
        return None;
    };
    Some((opponent, won, lost))
}

/// The win branch of a clash with a chosen opponent and no other outcome.
pub(crate) fn clash_win(operation: &Operation) -> Option<&ir::Program> {
    let (opponent, won, lost) = outcomes(operation)?;
    (opponent.is_none() && lost.instructions.is_empty()).then_some(won)
}

/// The clash action, then each outcome under the captured result (rule
/// 701.30). The players' choices wait inside the action, which is one
/// instruction of the staged sequence.
pub(super) fn lower(lowering: &mut Lowering, scope: &mut Scope, op: &Operation) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", op, NodeCapability::Engine(gap))
    };
    let Some((opponent, won, lost)) = outcomes(op) else {
        return Err(refuse(
            lowering,
            "clash with these participants or branches",
        ));
    };
    if scope.extent == Extent::Branch {
        return Err(refuse(lowering, "clash inside a conditional instruction"));
    }
    if !scope.keyword_actions.insert("Clash") {
        return Err(refuse(lowering, "a second clash in one program"));
    }
    let controller = scope.controller();
    let repeat = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Op::ConstBool {
        out: repeat,
        value: false,
    });
    let mut inputs = vec![controller, repeat];
    let named = opponent
        .map(|opponent| {
            lowering.field("opponents", |lowering| {
                super::players::lower_player(lowering, scope, opponent)
            })
        })
        .transpose()?;
    let read = names_opponent(won) || names_opponent(lost);
    scope.clash_opponent = match named {
        None if read && super::chosen::can_ask(lowering, scope) => {
            Some(super::chosen::clash_opponent(scope))
        }
        named => named,
    };
    inputs.extend(scope.clash_opponent);
    let count = u16::try_from(inputs.len()).expect("a clash has at most three inputs");
    super::operation::apply(scope, ActionKind::Clash, inputs, count);
    scope.emitter.capture(CaptureSpec {
        tag: CLASH_WIN_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Bool,
    });
    let result = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Op::LoadCapture {
        out: result,
        capture_tag: CLASH_WIN_CAPTURE,
    });
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    let then = outcome(lowering, scope, "won", won);
    let otherwise = outcome(lowering, scope, "lost", lost);
    scope.extent = extent;
    let (then, otherwise) = (then?, otherwise?);
    scope
        .emitter
        .push(super::flow::conditional(result, false, then, otherwise));
    Ok(())
}

/// Whether an outcome says "that player" for the opponent of this clash.
fn names_opponent(program: &ir::Program) -> bool {
    serde_json::to_string(program).is_ok_and(|text| text.contains(r#""ClashOpponent""#))
}

fn outcome(
    lowering: &mut Lowering,
    scope: &mut Scope,
    name: &'static str,
    program: &ir::Program,
) -> Lowered<Vec<Op>> {
    if program.instructions.is_empty() {
        return Ok(Vec::new());
    }
    super::event_successor::branches(lowering, scope, |lowering, scope| {
        super::flow::branch(lowering, scope, name, program)
    })
}

/// A spell's own object is a target parameter for the return to hand.
/// An optional preceding draw happens regardless of the clash outcome.
pub(super) fn spell(body: &ir::Program) -> Option<super::NodeBody> {
    use ir::Instruction::Effect;
    if let [ir::Instruction::Repeatable(process)] = body.instructions.as_slice() {
        return repeat(process);
    }
    let (Effect { operation, .. }, prefix) = body.instructions.split_last()? else {
        return None;
    };
    let steps = match prefix {
        [] => Vec::new(),
        [
            Effect {
                operation:
                    Operation::Draw {
                        amount: ir::Expr::Constant(count),
                        players: PlayerSet::One(AbilityController),
                    },
                ..
            },
        ] if (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count) => vec![(
            vizier_rules::ProposalKind::Draw,
            *count,
            vizier_rules::Capability::DrawProposal,
        )],
        _ => return None,
    };
    let [
        Effect {
            operation:
                Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    destination: ir::MovementDestination::OwnersHand(arrival),
                    qualifiers,
                },
            ..
        },
    ] = clash_win(operation)?.instructions.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let win =
        crate::compiler_resolution_movement::move_source(crate::ZoneMoveDestination::OwnerHand)?;
    let program = crate::compiler_clash::with_win(win, steps, false)?;
    let mut body = super::NodeBody::from_program(program);
    body.keyword_actions.insert("Clash");
    Some(body)
}

/// Repeat the entire process on a win, including the life loss and
/// draw. The shared Clash action charges fresh work for each iteration.
fn repeat(body: &ir::Program) -> Option<super::NodeBody> {
    use ir::Instruction::Effect;
    use vizier_rules::{Capability, ProgramKind, ProposalKind};
    let [
        Effect {
            operation:
                Operation::LoseLife {
                    amount: ir::Expr::Constant(loss),
                    players: PlayerSet::One(AbilityController),
                },
            ..
        },
        Effect {
            operation:
                Operation::Draw {
                    amount: ir::Expr::Constant(count),
                    players: PlayerSet::One(AbilityController),
                },
            ..
        },
        Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if *loss <= 0
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
        || !matches!(
            clash_win(operation)?.instructions.as_slice(),
            [Effect {
                operation: Operation::RepeatProcess,
                ..
            }]
        )
    {
        return None;
    }
    let win = super::emit::Emitter::default().finish(ProgramKind::Resolution);
    let steps = vec![
        (
            ProposalKind::LifeChange,
            -*loss,
            Capability::LifeChangeProposal,
        ),
        (ProposalKind::Draw, *count, Capability::DrawProposal),
    ];
    let mut body =
        super::NodeBody::from_program(crate::compiler_clash::with_win(win, steps, true)?);
    body.keyword_actions.insert("Clash");
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn a_clash_runs_each_outcome_under_its_result() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = |text: &str| {
            serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000007301",
                "name": "Clash Trial", "layout": "normal", "type_line": "Sorcery",
                "mana_cost": "{1}", "oracle_text": text, "keywords": ["Clash"],
            }))
            .unwrap()
        };
        let text = "Clash with an opponent. If you win, return Clash Trial to its owner's hand.";
        let (path, card) = compiler.compile_with_path(&source(text), &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let program = &card.abilities[0].program;
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::Clash,
                item_bound: 2,
                ..
            }
        )));
        assert!(!program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

        for good in [
            "Clash with an opponent. If you win, return target creature to its owner's hand.",
            "Clash Trial deals 3 damage to any target. Clash with an opponent. If you win, Clash Trial deals 2 damage to any target.",
        ] {
            let (path, result) = compiler.compile_with_path(&source(good), &rules);
            assert!(
                path == CompilePath::Node && result.is_ok(),
                "{good}: {result:?}"
            );
        }
        // The instruction cursor rebuilds the wait of a clash, so it follows
        // a completed destruction.
        let (path, result) = compiler.compile_with_path(
            &source(
                "Destroy target creature. Clash with an opponent. If you win, you gain 2 life.",
            ),
            &rules,
        );
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let destroyed = result.unwrap();
        let operations = &destroyed.abilities[0].program.operations;
        let at = |wanted: ActionKind| {
            operations
                .iter()
                .position(|op| matches!(op, Operation::ApplyAction { kind, .. } if *kind == wanted))
        };
        let (Some(destroy), Some(clash)) = (at(ActionKind::DestroyObject), at(ActionKind::Clash))
        else {
            panic!("destruction and clash: {operations:?}");
        };
        assert!(destroy < clash, "{operations:?}");
        let won = operations[clash + 1..]
            .iter()
            .filter(|op| matches!(op, Operation::If { .. }))
            .collect::<Vec<_>>();
        assert!(
            matches!(
                won.as_slice(),
                [Operation::If {
                    then_operations,
                    else_operations,
                    ..
                }] if !then_operations.is_empty() && else_operations.is_empty()
            ),
            "{operations:?}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&destroyed)).unwrap();
        let catalog = crate::build_catalog(vec![destroyed], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        // Another player chooses after the clash (rule 701.30d).
        let discard = "Clash with an opponent. If you win, target player discards two cards. Otherwise, that player discards a card.";
        let (path, result) = compiler.compile_with_path(&source(discard), &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let discarding = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&discarding)).unwrap();
        let catalog = crate::build_catalog(vec![discarding], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        // A clash has one result capture.
        let bad = "Clash with an opponent. If you win, draw a card. Clash with an opponent. If you win, draw a card.";
        let (path, result) = compiler.compile_with_path(&source(bad), &rules);
        assert!(path != CompilePath::Node || result.is_err(), "{bad}");
    }
}
