//! A cumulative upkeep cost that is an action (rules 702.24a and 118.3).
//!
//! The ability puts an age counter on the permanent, offers the payment, and
//! then does the action once for each age counter. Each run makes its own
//! choices. Without the payment the permanent is sacrificed.
//!
//! Only an action that is possible any number of times is read, so one test
//! before the offer covers all runs.
//!
//! Work: a bounded repetition with one run for each age counter.
use oracle_ir::counter::CounterName;
use oracle_ir_grammar::model::ir;
use vizier_rules::{IntegerComparison, Operation, ProgramKind, Register, ValueType};

use super::super::bindings::{Bindings, Resolution, Scope};
use super::super::body::{lower_program, lower_sequence};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{flow::accepted_payment, repeat_process, values};
use super::{TYPE, mechanic, triggered, triggered_part, your_upkeep};
use crate::oracle_node::frame::NodeAbility;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    actor: &ir::PlayerRef,
    action: &ir::Program,
) -> Lowered<NodeAbility> {
    let flip = one_flip(action);
    let action = flip.as_ref().unwrap_or(action);
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("an upkeep action without a test of each repetition"),
        )
    };
    let [ir::Instruction::Effect { operation, .. }] = action.instructions.as_slice() else {
        return Err(refused(lowering));
    };
    let opponent = |player: &ir::PlayerRef| {
        matches!(player, ir::PlayerRef::OneOf(set) if matches!(set.as_ref(),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
    };
    // Another actor than the payer is exact only when the instruction names
    // its own players.
    let names_players = matches!(operation, ir::Operation::CreateTokens { .. });
    if !(matches!(actor, ir::PlayerRef::AbilityController) || names_players && opponent(actor)) {
        return Err(refused(lowering));
    }
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let payer = scope.controller();
    // Rule 119.7 and 119.8: a life change can be impossible to pay, and the
    // offer of a repeated process has no place for that test.
    if matches!(
        operation,
        ir::Operation::GainLife { .. } | ir::Operation::LoseLife { .. }
    ) {
        return Err(refused(lowering));
    }
    match accepted_payment::possible(lowering, &mut scope, (actor, payer), action) {
        Some(Ok(None)) => {}
        Some(Err(refusal)) => return Err(refusal),
        Some(Ok(Some(_))) | None => return Err(refused(lowering)),
    }
    let source = ir::ObjectSet::One(ir::ObjectRef::Source);
    let age = oracle_ir::counter::CounterKind::Named(CounterName::AgeCounter);
    let put = one(ir::Operation::PutCounters {
        placements: vec![ir::CounterPlacement {
            recipients: ir::Recipients::Objects(source.clone()),
            kind: age.clone(),
            amount: ir::Expr::Constant(1),
            selection: None,
        }],
    });
    lower_sequence(lowering, &mut scope, &put)?;
    let give_up = one(ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects: source.clone(),
        choose: None,
    });
    let paid = accepted_payment::ask(&mut scope, payer);
    // The resolution goes on after the sacrifice: a program that can end
    // before a choice has no rebuild.
    scope.emitter.open_block();
    let declined = lower_program(lowering, &mut scope, &give_up);
    let else_operations = scope.emitter.close_block();
    declined?;
    scope.emitter.push(Operation::If {
        condition: paid,
        then_operations: Vec::new(),
        else_operations,
    });
    let counters = ir::Expr::CountCounters {
        recipients: Box::new(ir::Recipients::Objects(source)),
        kind: Some(age),
        information: ir::Information::CurrentOrLastKnown,
    };
    let runs = values::lower_int(lowering, &mut scope, &counters)?;
    let any = at_least_one(&mut scope, runs);
    let mut process = action.clone();
    process.instructions.push(ir::Instruction::Effect {
        result: ir::ResultId(0),
        operation: ir::Operation::RepeatProcess,
    });
    repeat_process::bounded(lowering, &mut scope, (runs, &[paid, any]), &process)?;
    if vizier_rules::choice_prefix::staged_gap(
        &scope.emitter.clone().finish(ProgramKind::TriggerResolution),
    )
    .is_some()
    {
        return Err(refused(lowering));
    }
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let mut node = triggered(your_upkeep(), Vec::new(), program, Vec::new(), None);
    let NodeAbility::Triggered(definition) = &mut node else {
        return Err(refused(lowering));
    };
    definition.body.tokens = scope.tokens;
    definition.body.keyword_actions = scope.keyword_actions;
    Ok(mechanic(
        Some("Cumulative upkeep"),
        vec![triggered_part(
            node,
            Vec::new(),
            None,
            "keyword.cumulative_upkeep",
            "upkeep.cumulative_payment",
        )],
    ))
}

/// "Cumulative upkeep—Flip a coin": a series of one flip is one flip.
fn one_flip(action: &ir::Program) -> Option<ir::Program> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::FlipCoinSeries {
                    players: ir::PlayerSet::One(player),
                    protocol,
                    repetition: ir::CoinRepetition::Count(ir::Expr::Constant(1)),
                },
            ..
        },
    ] = action.instructions.as_slice()
    else {
        return None;
    };
    Some(one(ir::Operation::FlipCoin {
        player: player.clone(),
        protocol: *protocol,
    }))
}

fn one(operation: ir::Operation) -> ir::Program {
    ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(0),
            operation,
        }],
    }
}

fn at_least_one(scope: &mut Scope, value: Register) -> Register {
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: value,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    out
}

/// A cumulative upkeep that is a number of cards.
#[derive(Clone, Copy)]
pub(super) enum Cards<'a> {
    Discard(&'a ir::ObjectFilter),
    /// A draw can be chosen also with an empty library (rule 121.3).
    Draw,
}

/// "Cumulative upkeep—Discard a card" or "Draw a card": one payment of as
/// many cards as the permanent has age counters, paid as a whole or not at
/// all (rules 118.3 and 702.24a). The count is read once, so it is stated as
/// one payment.
pub(super) fn cards(lowering: &mut Lowering, count: i64, act: Cards<'_>) -> Lowered<NodeAbility> {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let source = ir::ObjectSet::One(ir::ObjectRef::Source);
    let age = oracle_ir::counter::CounterKind::Named(CounterName::AgeCounter);
    let counters = ir::Expr::CountCounters {
        recipients: Box::new(ir::Recipients::Objects(source.clone())),
        kind: Some(age.clone()),
        information: ir::Information::CurrentOrLastKnown,
    };
    let cards = if count == 1 {
        counters
    } else {
        ir::Expr::Multiply(Box::new(ir::Expr::Constant(count)), Box::new(counters))
    };
    let mut program = one(ir::Operation::PutCounters {
        placements: vec![ir::CounterPlacement {
            recipients: ir::Recipients::Objects(source.clone()),
            kind: age,
            amount: ir::Expr::Constant(1),
            selection: None,
        }],
    });
    program.instructions.push(ir::Instruction::Effect {
        result: ir::ResultId(1),
        operation: ir::Operation::PayCost {
            player: ir::PlayerRef::AbilityController,
            cost: ir::Cost {
                parts: vec![match act {
                    Cards::Discard(filter) => ir::CostPart::Discard {
                        count: cards,
                        filter: filter.clone(),
                        random: false,
                    },
                    Cards::Draw => ir::CostPart::Draw { count: cards },
                }],
            },
            optional: true,
        },
    });
    program.instructions.push(ir::Instruction::If {
        condition: ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(1)))),
        then: one(ir::Operation::Sacrifice {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: source,
            choose: None,
        }),
        otherwise: ir::Program {
            instructions: Vec::new(),
        },
    });
    lower_program(lowering, &mut scope, &program)?;
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let node = triggered(your_upkeep(), Vec::new(), program, Vec::new(), None);
    Ok(mechanic(
        Some("Cumulative upkeep"),
        vec![triggered_part(
            node,
            Vec::new(),
            None,
            "keyword.cumulative_upkeep",
            "upkeep.cumulative_payment",
        )],
    ))
}
