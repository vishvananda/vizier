//! Joint reveal windows are selected before either batch can change the game.
use super::{NodeAbility, bindings::Scope, card_sets, context::Lowering, tests::audit};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, ObjectSetZoneChangeMode, Operation, Program, ProposalKind, SelectorKind,
    choice_prefix::staged_sequence,
};

fn lower(text: &str) -> Program {
    let audits = audit("Sorcery", text);
    let Some(NodeAbility::Spell(spell)) = audits.first().and_then(|row| row.lowered.as_ref())
    else {
        panic!("expected a lowered public observation: {audits:?}");
    };
    let program = spell.program.clone();
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn reveal(program: &Program) -> usize {
    let mut reveals = program.operations.iter().enumerate().filter(|(_, op)| {
        matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                ..
            }
        )
    });
    let (at, _) = reveals.next().expect("one shared reveal");
    assert!(reveals.next().is_none());
    assert!(!program.operations[..at].iter().any(|op| matches!(
        op,
        Operation::Simultaneous { .. } | Operation::ApplyAction { .. }
    )));
    assert!(
        program.operations[at + 1..]
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { .. }))
    );
    at
}

#[test]
fn fixed_window_is_one_reveal_followed_by_two_batches() {
    let program = lower(
        "Each player reveals the top five cards of their library, puts all land cards revealed this way onto the battlefield tapped, and exiles the rest.",
    );
    let position = reveal(&program);
    let before = &program.operations[..position];
    assert!(before.iter().any(|op| matches!(op, Operation::Select {
        selector: SelectorKind::TopLibraryCardsOfPlayers, inputs, ..
    } if inputs.len() == 2 && before.iter().any(|op| matches!(
        op, Operation::ConstInt { out, value: 5 } if *out == inputs[1]
    )))));
    assert_eq!(
        program.operations[position..]
            .iter()
            .filter(|op| matches!(op, Operation::Simultaneous { .. }))
            .count(),
        2
    );
}

#[test]
fn computed_windows_gather_before_entry_and_order_only_the_remainder() {
    let program = lower(
        "Each player reveals a number of cards from the top of their library equal to the number of nonland permanents they control, puts all permanent cards they revealed this way onto the battlefield, and puts the rest into their graveyard.",
    );
    let position = reveal(&program);
    assert!(program.operations[..position].iter().any(|op| matches!(
        op, Operation::ForEach { operations, .. }
        if operations.iter().any(|op| matches!(op, Operation::Select {
            selector: SelectorKind::TopObjectsInRegion, inputs, ..
        } if inputs.len() == 2))
    )));
    let order = program
        .operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::PlayersObjectSelection,
                    ..
                }
            )
        })
        .unwrap();
    assert!(
        program.operations[position..order]
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { .. }))
    );
    assert!(program.operations[order..].iter().any(|op| matches!(
        op, Operation::ConstInt { value, .. } if ObjectSetZoneChangeMode::from_operand(*value)
            == Some(ObjectSetZoneChangeMode::IntoOwnersGraveyards)
    )));
    assert!(staged_sequence(&program));
}

#[test]
fn a_foreign_segment_is_not_the_loop_players_observation() {
    let body = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            operation: ir::Operation::Reveal {
                objects: ir::ObjectSet::Take {
                    objects: Box::new(ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Players {
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                            zone: ir::EventZone::Library,
                        },
                        kind: ir::ObjectKind::Card,
                        filter: ir::ObjectFilter::Any,
                    }),
                    count: ir::Expr::Constant(5),
                    from: ir::SequenceEnd::Top,
                },
            },
            result: ir::ResultId(0),
        }],
    };
    let mut scope = Scope::default();
    let mut lowering = Lowering::default();
    assert!(
        card_sets::reveal_each(&mut lowering, &mut scope, &ir::PlayerSet::All, 0, &body).is_none()
    );
    assert!(scope.emitter.program_is_empty());
}
