//! A guess is an answer about a fact, not a choice of the fact itself.
//! Only the public question goes to the guesser. A hand is tested when
//! revealed, and a private card is tested only after the answer (608.2d).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, DecisionKind, IntegerComparison, IntegerFunction, MAXIMUM_BOUNDED_ITEMS,
    ObjectPredicate, Operation, QueryKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{chosen_filter, flow, players, values};

#[derive(Debug, Clone, Copy)]
pub(super) enum Receipt {
    Hand {
        owner: Register,
        name: Register,
        answer: Register,
    },
    Card {
        owner: Register,
        cards: Register,
        guesser: Register,
        threshold: i64,
    },
    Tested(Register),
}

pub(super) fn tests_answer(instruction: &ir::Instruction) -> bool {
    matches!(
        instruction,
        ir::Instruction::If {
            condition: ir::Condition::Outcome(ir::PriorOutcome::GuessedWrong),
            ..
        }
    )
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("public guess about a name or a single private card"),
        )
    };
    let ir::Operation::Guess {
        actor: ir::PlayerSet::One(actor),
        player,
        object,
        filter,
    } = operation
    else {
        return Err(refuse(lowering));
    };
    if scope.guess.is_some() || scope.paying_cost || scope.branch_blocks != 0 {
        return Err(refuse(lowering));
    }
    let guesser = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    })?;
    let owner = scope.controller();
    let receipt = if let (
        Some(ir::PlayerRef::AbilityController),
        None,
        Some(ir::ObjectFilter::Chosen(ir::ValueKind::CardName)),
    ) = (player, object, filter)
        && matches!(
            scope.choice,
            Some(super::chosen::Choice::CardName(crate::NameRestriction::Any))
        )
        && let Some(name) = chosen_filter::card_name(scope)
    {
        let answer = ask(
            scope,
            guesser,
            SelectorKind::HandNameGuessOptions,
            vec![owner, name],
        );
        Receipt::Hand {
            owner,
            name,
            answer,
        }
    } else if let (
        None,
        Some(ir::ObjectRef::Result {
            result,
            phase: ir::ObjectPhase::After,
            index: 0,
        }),
        Some(ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(threshold),
                },
        }),
    ) = (player, object, filter)
        && let Some((selected, cards)) = scope.single_hand_choice.take()
        && selected == result.0
        && scope.emitter.unchanged_since(cards)
    {
        Receipt::Card {
            owner,
            cards,
            guesser,
            threshold: *threshold,
        }
    } else {
        return Err(refuse(lowering));
    };
    scope.guess = Some(receipt);
    Ok(())
}

fn ask(
    scope: &mut Scope,
    player: Register,
    selector: SelectorKind,
    inputs: Vec<Register>,
) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum: 2,
    });
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::Choose {
        out,
        player,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot,
        maximum: 1,
    });
    out
}

/// No card in hand means no object to guess about (609.3). Keep both the
/// question and the conditional program inside this existence test.
pub(super) fn guard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let Receipt::Card {
        owner,
        cards,
        guesser,
        threshold,
    } = scope.guess?
    else {
        return None;
    };
    if !matches!(
        condition,
        ir::Condition::Outcome(ir::PriorOutcome::GuessedWrong)
    ) {
        return None;
    }
    let present = nonempty(scope, cards);
    scope.emitter.open_block();
    let bound = scope.emitter.constant(threshold);
    let answer = ask(
        scope,
        guesser,
        SelectorKind::ManaValueGuessOptions,
        vec![owner, cards, bound],
    );
    let wrong = mismatch(
        scope,
        answer,
        cards,
        ObjectPredicate::CompareInput {
            number: vizier_rules::ObjectNumber::ManaValue,
            comparison: IntegerComparison::GreaterThan,
            input: 0,
        },
        bound,
        1,
    );
    scope.guess = Some(Receipt::Tested(wrong));
    let result = flow::lower_if(lowering, scope, condition, then, otherwise);
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: present,
        then_operations,
        else_operations: Vec::new(),
    });
    Some(result)
}

pub(super) fn wrong(scope: &mut Scope) -> Option<Register> {
    let wrong = match scope.guess? {
        Receipt::Hand {
            owner,
            name,
            answer,
        } => {
            let (revealed, cards) = scope.revealed_hand?;
            if owner != revealed {
                return None;
            }
            mismatch(
                scope,
                answer,
                cards,
                ObjectPredicate::HasCardNameInput(0),
                name,
                MAXIMUM_BOUNDED_ITEMS,
            )
        }
        Receipt::Tested(wrong) => wrong,
        Receipt::Card { .. } => return None,
    };
    scope.guess = None;
    Some(wrong)
}

fn nonempty(scope: &mut Scope, objects: Register) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let left = values::query_int(scope, QueryKind::ObjectSetSize, objects);
    let right = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison: IntegerComparison::GreaterThan,
    });
    out
}

fn mismatch(
    scope: &mut Scope,
    answer: Register,
    objects: Register,
    predicate: ObjectPredicate,
    input: Register,
    maximum: u16,
) -> Register {
    let matched = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::SelectMatching {
        out: matched,
        objects,
        predicate,
        inputs: vec![input],
        maximum,
    });
    let truth = nonempty(scope, matched);
    // The proposition is existential even when several cards match.
    let one = scope.emitter.constant(1);
    let zero = scope.emitter.constant(0);
    let mut bit = |value| {
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::IntegerFunction {
            out,
            function: IntegerFunction::Choose,
            inputs: vec![value, one, zero],
        });
        out
    };
    let left = bit(answer);
    let right = bit(truth);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison: IntegerComparison::NotEqual,
    });
    out
}
