//! Owner of staged decisions within instruction sequences, including the
//! controller's "draw N cards, then discard M cards".
//!
//! Rule 608.2c: the controller follows the instructions in order. The
//! discard waits for the player's choice (rule 608.2d) after the draw
//! has been performed, so the draw and the discard are one resumable
//! action, `DrawThenDiscardChosen`, which draws and then asks for the
//! discard.

pub(super) mod chosen_pair_emit;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    ProposalKind, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};

/// The trigger cursor reconstructs this captured-payment decision after the
/// draw has committed. Its two parameters have distinct engine bindings.
pub(super) fn captured_payment_discard(program: &Program, paid: Register) -> bool {
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || program.parameters.len() != 2
        || paid.value_type != ValueType::Int
    {
        return false;
    }
    let Some(player) = program
        .parameters
        .iter()
        .copied()
        .find(|parameter| *parameter != paid)
    else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::DiscardChosen,
            inputs: discard,
            continuation_slot: Some(_),
            item_bound,
        },
    ] = else_operations.as_slice()
    else {
        return false;
    };
    player.value_type == ValueType::Player
        && *count > 0
        && *minimum > 0
        && draw.as_slice() == [player, *amount]
        && *left == paid
        && right == threshold
        && condition == holds
        && then_operations.is_empty()
        && discard.as_slice() == [player, player]
        && *item_bound == MAXIMUM_BOUNDED_ITEMS
}

/// The counts of the controller's draw that the next instruction follows
/// with a chosen discard.
pub fn draw_then_discard(rest: &[ir::Instruction]) -> Option<(u16, u16)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(draw),
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Discard {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(discard),
                    random: false,
                },
            ..
        },
        ..,
    ] = rest
    else {
        return None;
    };
    counts(*draw, *discard)
}

/// A payment-color count is bounded by the five colors, including zero.
/// The action must still discard when no colored mana was spent.
pub(super) fn color_draw_then_discard(rest: &[ir::Instruction]) -> Option<(&ir::Expr, u16)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount,
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Discard {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(discard),
                    random: false,
                },
            ..
        },
        ..,
    ] = rest
    else {
        return None;
    };
    if !super::spent_mana::distinct_cast_colors(amount) {
        return None;
    }
    Some((amount, counts(1, *discard)?.1))
}

pub(super) fn emit_color_draw_then_discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    draw: &ir::Expr,
    discard: u16,
) -> Lowered<()> {
    let player = scope.controller();
    let draw = super::values::nonnegative(lowering, scope, draw)?;
    let discard = scope.emitter.constant(i64::from(discard));
    let only_if_drawn = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: only_if_drawn,
        value: false,
    });
    super::operation::apply(
        scope,
        ActionKind::DrawThenDiscardChosen,
        vec![player, draw, discard, only_if_drawn],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// The counts of the one operation that draws and then discards.
pub fn draw_then_discard_operation(operation: &ir::Operation) -> Option<(u16, u16)> {
    let ir::Operation::DrawThenDiscard {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        draw: ir::Expr::Constant(draw),
        discard: ir::Expr::Constant(discard),
    } = operation
    else {
        return None;
    };
    counts(*draw, *discard)
}

/// A single announced player is both the drawer and the chooser. The
/// private discard must use that player's hand, even across a suspension.
pub(super) fn targeted_draw_then_discard(
    rest: &[ir::Instruction],
) -> Option<(&ir::PlayerRef, u16, u16)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    players: ir::PlayerSet::One(player @ ir::PlayerRef::Target { slot, index }),
                    amount: ir::Expr::Constant(draw),
                },
            ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Discard {
                    players:
                        ir::PlayerSet::One(ir::PlayerRef::Target {
                            slot: other,
                            index: position,
                        }),
                    amount: ir::Expr::Constant(discard),
                    random: false,
                },
            ..
        },
    ] = rest
    else {
        return None;
    };
    if slot.0 != other.0 || index != position {
        return None;
    }
    let (draw, discard) = counts(*draw, *discard)?;
    Some((player, draw, discard))
}

pub(super) fn counts(draw: i64, discard: i64) -> Option<(u16, u16)> {
    let count = |value: i64| {
        u16::try_from(value)
            .ok()
            .filter(|value| (1..=MAXIMUM_BOUNDED_ITEMS).contains(value))
    };
    Some((count(draw)?, count(discard)?))
}

/// Emit the draw and the discard as the one action the engine resumes.
pub fn emit_draw_then_discard(scope: &mut Scope, draw: u16, discard: u16, from_draw: bool) {
    let player = scope.controller();
    emit_player_draw_discard(scope, player, draw, discard, from_draw);
}

pub(super) fn emit_player_draw_discard(
    scope: &mut Scope,
    player: Register,
    draw: u16,
    discard: u16,
    from_draw: bool,
) {
    let draw = scope.emitter.constant(i64::from(draw));
    let discard = scope.emitter.constant(i64::from(discard));
    let only_if_drawn = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: only_if_drawn,
        value: from_draw,
    });
    super::operation::apply(
        scope,
        ActionKind::DrawThenDiscardChosen,
        vec![player, draw, discard, only_if_drawn],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

/// A performed amount is a receipt for the actual event. Keep the ordered
/// opponent losses and the single gain together through replacement effects.
pub(super) fn opponent_drain(rest: &[ir::Instruction]) -> Option<&ir::Expr> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::LoseLife {
                    players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                    amount,
                },
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Performed(receipt),
                },
            ..
        },
    ] = rest
    else {
        return None;
    };
    (result.0 == receipt.0).then_some(amount)
}

pub(super) fn emit_opponent_drain(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: &ir::Expr,
) -> Lowered<()> {
    let controller = scope.controller();
    let recipients = super::players::turn_order(scope);
    let loss = lowering.field("amount", |lowering| {
        super::values::nonnegative(lowering, scope, amount)
    })?;
    super::operation::apply(
        scope,
        ActionKind::DrainOpponentLife,
        vec![recipients, controller, loss],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// Read a complete choice and its two dependent effects without inferring
/// the unselected set from the result of the sacrifice.
pub(super) fn choose_sacrifice_counter(program: &ir::Program) -> Option<(u16, u32)> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::PlayerOrControllerOf(recipients),
                    objects: ir::ObjectSet::Targets(slot),
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || !matches!(recipients.as_ref(), ir::Recipients::Objects(ir::ObjectSet::Targets(other)) if other.0 == slot.0)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(selected),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(selected.as_ref(), ir::ObjectSet::Selected(id) if id.0 == result.0) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::Performer(performer)),
                    objects: ir::ObjectSet::Selected(sacrificed),
                    choose: None,
                },
            ..
        },
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    if performer.0 != result.0
        || sacrificed.0 != result.0
        || !matches!(&placement.recipients, ir::Recipients::Objects(ir::ObjectSet::Unselected(id)) if id.0 == result.0)
        || !matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(-1, -1)
        )
        || !matches!(placement.amount, ir::Expr::Constant(1))
        || placement.selection.is_some()
    {
        return None;
    }
    Some((slot.0, result.0))
}

#[cfg(test)]
mod chosen_sacrifice_counter_tests {
    use oracle_ir_grammar::model::ir;
    use serde_json::{Value, json};

    fn printed() -> Value {
        json!({"instructions":[
            {"kind":"Effect","args":{"result":7,"operation":{"kind":"ChooseObjects","args":{
                "player":{"kind":"PlayerOrControllerOf","args":{"kind":"Objects","args":{"kind":"Targets","args":3}}},
                "objects":{"kind":"Targets","args":3},"count":{"AsManyAsCan":{"kind":"Constant","args":1}},"constraints":[]}}}},
            {"kind":"If","args":{
                "condition":{"kind":"Compare","args":{"left":{"kind":"CountObjects","args":{"kind":"Selected","args":7}},"test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":1}}}}},
                "otherwise":{"instructions":[]},"then":{"instructions":[
                    {"kind":"Effect","args":{"result":9,"operation":{"kind":"Sacrifice","args":{"players":{"kind":"One","args":{"kind":"Performer","args":7}},"objects":{"kind":"Selected","args":7},"choose":null}}}},
                    {"kind":"Effect","args":{"result":10,"operation":{"kind":"PutCounters","args":{"placements":[{"amount":{"kind":"Constant","args":1},"kind":{"PowerToughness":[-1,-1]},"recipients":{"kind":"Objects","args":{"kind":"Unselected","args":7}},"selection":null}]}}}}
                ]}
            }}
        ]})
    }

    fn read(value: Value) -> Option<(u16, u32)> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        super::choose_sacrifice_counter(&program)
    }

    #[test]
    fn reads_the_complete_shape_without_fixed_slots() {
        assert_eq!(read(printed()), Some((3, 7)));
    }

    #[test]
    fn choice_requires_the_announced_shared_controller_group() {
        let program: ir::Program = serde_json::from_value(printed()).unwrap();
        let mut lowering = super::super::context::Lowering::default();
        let mut scope = super::super::bindings::Scope::default();
        assert!(super::super::body::lower_program(&mut lowering, &mut scope, &program).is_err());
    }

    #[test]
    fn refuses_different_operands_or_relations() {
        for (path, value) in [
            ("/instructions/0/args/operation/args/objects/args", json!(4)),
            (
                "/instructions/1/args/condition/args/left/args/args",
                json!(8),
            ),
            (
                "/instructions/1/args/condition/args/test/args/comparison",
                json!("Greater"),
            ),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/players/args/args",
                json!(8),
            ),
            (
                "/instructions/1/args/then/instructions/1/args/operation/args/placements/0/recipients/args/args",
                json!(8),
            ),
            (
                "/instructions/1/args/then/instructions/1/args/operation/args/placements/0/amount/args",
                json!(2),
            ),
            (
                "/instructions/1/args/then/instructions/1/args/operation/args/placements/0/kind",
                json!({"PowerToughness":[1,1]}),
            ),
        ] {
            let mut program = printed();
            *program.pointer_mut(path).unwrap() = value;
            assert_eq!(read(program), None, "{path}");
        }
    }
}
