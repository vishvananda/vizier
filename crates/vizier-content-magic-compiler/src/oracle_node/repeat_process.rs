//! "Repeat this process" (rule 608.2c): the grammar gives the process as its
//! own program. When that process is where the resolution starts, one action
//! at each "repeat this process" goes back to the start, and the program reads
//! the state again. The instructions after the process follow its last pass.
//! A process with a number of runs reads that number once, marks its start
//! and goes back to the mark until it has run that often.
//!
//! Work: one pass over the process here. The engine charges one pass at a time,
//! and `MAXIMUM_BOUNDED_ITEMS` bounds the passes.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, IntegerComparison, Operation, PERFORMED_ARRIVALS_CAPTURE,
    PERFORMED_HAND_CARDS_CAPTURE, REPEAT_COUNT_CAPTURE, Register, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::{body, coin, performed, recorded_moves};
use crate::gather::Gather as _;

/// Lower the process of `program` and note its moves. A later pass moves other
/// cards under the same instruction, so no register holds them all.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<()> {
    let before: BTreeSet<u32> = scope.batch_moves.keys().copied().collect();
    let movers = scope.movers.clone();
    let whole = restarts_here(scope, program);
    let lowered = process(lowering, scope, program);
    note_passes(scope, &before);
    if whole {
        scope.process_movers = scope.movers.difference(&movers).copied().collect();
    }
    lowered
}

/// "For each nonland card exiled this way", read after a process that is the
/// start of its resolution: the running totals of the resolution hold what
/// every pass moved. The set is that of all the movers of the process, or the
/// cards that the one move to a hand put there, when each other mover is a
/// scan, which puts no card into a hand. `None` is another set or place.
pub(super) fn moved(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (source, predicate) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), Some(filter))
    } else {
        (objects, None)
    };
    if scope.restartable
        || !scope.emitter.at_root()
        || scope.process_movers.is_empty()
        || !scope.unnumbered.is_empty()
        || !scope.movers.is_subset(&scope.process_movers)
    {
        return None;
    }
    let tag = tag_of(scope, source)?;
    let total = performed::running_total(scope, tag);
    let Some(predicate) = predicate else {
        return Some(Ok(total));
    };
    // "Exiled this way" with the zone in the filter: those that are there.
    let rest;
    let (total, predicate) = if let Some(way) = recorded_moves::this_way(predicate) {
        if way.players.is_some() || way.rest.is_empty() {
            return None;
        }
        rest = ir::ObjectFilter::AllOf(way.rest.iter().map(|part| (*part).clone()).gather());
        (recorded_moves::within(scope, total, way.zone), &rest)
    } else {
        (total, predicate)
    };
    Some(
        recorded_moves::matching(lowering, scope, total, predicate, false).map(|set| match set {
            Objects::Set(set, _) => set,
            Objects::One(object) => object,
        }),
    )
}

fn tag_of(scope: &Scope, source: &ir::ObjectSet) -> Option<u16> {
    if let ir::ObjectSet::Union(parts) = source {
        let mut named = BTreeSet::new();
        for part in parts {
            let ir::ObjectSet::Transition {
                result,
                phase: ir::ObjectPhase::After,
            } = part
            else {
                return None;
            };
            named.insert(result.0);
        }
        return (named == scope.process_movers).then_some(PERFORMED_ARRIVALS_CAPTURE);
    }
    let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::After,
        from: Some(ir::EventZone::Exile),
        to: Some(ir::EventZone::Hand),
    } = source
    else {
        return None;
    };
    let scans = scope
        .process_movers
        .iter()
        .filter(|mover| **mover != result.0)
        .all(|mover| scope.scan_matches.contains_key(mover));
    (scope.process_movers.contains(&result.0) && scans).then_some(PERFORMED_HAND_CARDS_CAPTURE)
}

fn note_passes(scope: &mut Scope, before: &BTreeSet<u32>) {
    let new = scope
        .batch_moves
        .keys()
        .copied()
        .filter(|result| !before.contains(result));
    scope.pass_moves.extend(new);
}

/// Lower the process of `program`. The owners of a coin process and of a
/// repeated choice of a card take their programs; every other process goes
/// back to the start of the resolution.
fn process(lowering: &mut Lowering, scope: &mut Scope, program: &ir::Program) -> Lowered<()> {
    if scope.life_stakes.is_some() {
        return coin::repeat_stakes(lowering, scope, program);
    }
    if restarts_here(scope, program) {
        scope.restartable = true;
        let lowered = body::lower_sequence(lowering, scope, program);
        scope.restartable = false;
        return lowered;
    }
    if scope.extent == Extent::Whole && scope.resolution == Resolution::Spell {
        coin::repeat(lowering, scope, program)
    } else {
        body::repeated_choice::repeat(lowering, scope, program)
    }
}

/// A restart returns to one mark in the root and uses one capture.
fn can_start(scope: &Scope) -> bool {
    matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) && scope.loop_player.is_none()
        && scope.loop_object.is_none()
        && scope.coin_process.is_none()
        && scope.life_stakes.is_none()
        && !scope.in_repeated_choice
        && !scope.restartable
        && !scope.process_mark
        && scope.emitter.at_root()
}

/// "Repeat this process X more times": `amount` is the number of runs in all.
/// The body runs no time when the number is zero.
pub(super) fn lower_capped(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    amount: &ir::Expr,
    program: &ir::Program,
) -> Lowered<()> {
    if !can_start(scope) || flips(program) || tail(program).is_none() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("a bounded repetition inside another process"),
        ));
    }
    let (runs, guard) = lowering.field("amount", |lowering| count(lowering, scope, amount))?;
    bounded(lowering, scope, (runs, guard.as_slice()), program)
}

/// A counted keyword is a process with one action and an implicit repeat.
/// Read its count once, before any effect or decision of the first pass.
pub(super) fn counted_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    times: &ir::Expr,
    action: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    if !can_start(scope) {
        return Err(lowering.refuse(
            "Expr",
            times,
            NodeCapability::Engine("a bounded repetition inside another process"),
        ));
    }
    let (runs, guard) = lowering.field("times", |lowering| count(lowering, scope, times))?;
    passes(
        lowering,
        scope,
        (runs, guard.as_slice()),
        |lowering, scope| {
            action(lowering, scope)?;
            again(scope);
            Ok(())
        },
    )
}

fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: &ir::Expr,
) -> Lowered<(Register, Option<Register>)> {
    let runs = super::values::lower_int(lowering, scope, amount)?;
    let guard = (!positive(amount)).then(|| {
        let one = scope.emitter.constant(1);
        let guard = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: guard,
            left: runs,
            right: one,
            comparison: IntegerComparison::GreaterThanOrEqual,
        });
        guard
    });
    Ok((runs, guard))
}

/// Emit a process of at most `runs` passes, which starts here. A pass runs only
/// while each of `guards` holds.
pub(super) fn bounded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (runs, guards): (Register, &[Register]),
    program: &ir::Program,
) -> Lowered<()> {
    passes(lowering, scope, (runs, guards), |lowering, scope| {
        lowering.field("body", |lowering| {
            body::lower_sequence(lowering, scope, program)
        })
    })
}

fn passes(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (runs, guards): (Register, &[Register]),
    pass: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    super::operation::apply(scope, ActionKind::ProcessStart, Vec::new(), 1);
    scope.process_mark = true;
    scope.restartable = true;
    scope.repeat_runs = Some(runs);
    let before: BTreeSet<u32> = scope.batch_moves.keys().copied().collect();
    let extent = scope.extent;
    if !guards.is_empty() {
        scope.extent = Extent::Branch;
    }
    for _ in guards {
        scope.emitter.open_block();
    }
    let lowered = pass(lowering, scope);
    for &condition in guards.iter().rev() {
        let then_operations = scope.emitter.close_block();
        scope.emitter.push(Operation::If {
            condition,
            then_operations,
            else_operations: Vec::new(),
        });
    }
    scope.extent = extent;
    scope.restartable = false;
    scope.repeat_runs = None;
    note_passes(scope, &before);
    lowered
}

/// Whether the number is one or more whatever the game does.
fn positive(amount: &ir::Expr) -> bool {
    if let ir::Expr::Constant(value) = amount {
        return *value > 0;
    }
    if let ir::Expr::Add(left, right) = amount {
        let natural = |part: &ir::Expr| positive(part) || matches!(part, ir::Expr::AnnouncedX);
        return (positive(left) && natural(right)) || (natural(left) && positive(right));
    }
    false
}

/// Emit the action that repeats the process.
pub(super) fn again(scope: &mut Scope) {
    scope.emitter.capture(CaptureSpec {
        tag: REPEAT_COUNT_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    });
    match scope.repeat_runs {
        Some(runs) => {
            super::operation::apply(scope, ActionKind::RepeatProcessCapped, vec![runs], 1);
        }
        None => super::operation::apply(scope, ActionKind::RepeatProcess, Vec::new(), 1),
    }
}

/// Whether nothing precedes the process, each of its "repeat this process" is
/// the last thing that a pass does, and no other owner holds its shape.
fn restarts_here(scope: &Scope, program: &ir::Program) -> bool {
    matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) && scope.loop_player.is_none()
        && scope.loop_object.is_none()
        && scope.coin_process.is_none()
        && !scope.in_repeated_choice
        && !scope.restartable
        && scope.emitter.body_is_empty()
        && !older_owner(program, scope.resolution)
        && tail(program) == Some(true)
}

/// Whether an older owner lowers the process: a chosen value or a loop over
/// players starts its own round, and the coin of a spell decides its own
/// repeat. In an ability, a pass that begins with its flip takes the coin as
/// one more step. A choice before the flip has no continuation at the call.
fn older_owner(program: &ir::Program, resolution: Resolution) -> bool {
    // The payments of any amount add up over the passes in their tally.
    let round = if let Some(ir::Instruction::ForEachPlayer { binding, body, .. }) =
        program.instructions.first()
    {
        super::paid_amount::life_of_each(binding, body).is_none()
    } else {
        matches!(
            program.instructions.first(),
            Some(
                ir::Instruction::Effect {
                    operation: ir::Operation::ChooseValue { .. },
                    ..
                } | ir::Instruction::ForEachPlayerInTurnOrder { .. }
            )
        )
    };
    let flip_first = matches!(
        program.instructions.first(),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::FlipCoin { .. },
            ..
        })
    );
    round || flips(program) && (resolution == Resolution::Spell || !flip_first)
}

fn flips(program: &ir::Program) -> bool {
    program.instructions.iter().any(|instruction| {
        if let ir::Instruction::Effect { operation, .. } = instruction {
            return matches!(operation, ir::Operation::FlipCoin { .. });
        }
        if let ir::Instruction::If {
            then, otherwise, ..
        } = instruction
        {
            return flips(then) || flips(otherwise);
        }
        if let ir::Instruction::Optional { body, .. }
        | ir::Instruction::ForEachPlayer { body, .. } = instruction
        {
            return flips(body);
        }
        if let ir::Instruction::Group(body) = instruction {
            return flips(body);
        }
        false
    })
}

/// Whether the program repeats, only as its last step. `None` if a repeat
/// stands where more of the pass would follow it.
fn tail(program: &ir::Program) -> Option<bool> {
    let mut found = false;
    for (index, instruction) in program.instructions.iter().enumerate() {
        let repeats = repeats(instruction)?;
        if repeats && index + 1 != program.instructions.len() {
            return None;
        }
        found |= repeats;
    }
    Some(found)
}

/// Whether the instruction can end the pass with a repeat. `None` if it holds
/// a repeat that is not its last step.
fn repeats(instruction: &ir::Instruction) -> Option<bool> {
    if let ir::Instruction::Effect { operation, .. } = instruction {
        return Some(matches!(operation, ir::Operation::RepeatProcess));
    }
    if let ir::Instruction::If {
        then, otherwise, ..
    } = instruction
    {
        let then = tail(then)?;
        let otherwise = tail(otherwise)?;
        return Some(then || otherwise);
    }
    if let ir::Instruction::Optional { body, .. } = instruction {
        return tail(body);
    }
    if let ir::Instruction::Group(body) = instruction {
        return tail(body);
    }
    // A repeat in any other instruction has no owner here.
    Some(false)
}
