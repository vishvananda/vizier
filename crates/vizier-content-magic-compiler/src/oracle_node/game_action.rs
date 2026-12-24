//! The keyword actions that win the game, exchange control, or change the
//! turn schedule.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, AddedPhaseSet, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    ProposalKind, QueryKind, Register, SelectorKind, TurnSkipPart, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::keyword_action::{controller_acts, single_actor};
use super::operation::apply;

/// An ability whose one instruction is time travel uses the spell's program.
pub(super) fn sole_time_travel(program: &ir::Program, triggered: bool) -> Option<super::NodeBody> {
    let kind = if triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    (program.instructions.len() == 1)
        .then(|| super::keyword_action::time_travel(program, kind))
        .flatten()
}

/// Dispatches the actions of this module. Any other action stays refused.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    action: &ir::KeywordAction,
) -> Lowered<()> {
    if let ir::KeywordAction::WinGame = action {
        win(lowering, scope, actor)
    } else if let ir::KeywordAction::ExchangeControl { first, second } = action {
        exchange_control(lowering, scope, operation, actor, first, second)
    } else if let ir::KeywordAction::Skip { part, times } = action {
        skip(lowering, scope, actor, *part, times.as_ref())
    } else if let ir::KeywordAction::AdditionalPhase { phases } = action {
        additional_phase(lowering, scope, operation, actor, *phases)
    } else {
        Err(lowering.refuse("Operation", operation, NodeCapability::Lowering))
    }
}

/// "You win the game" (CR 104.2b).
fn win(lowering: &mut Lowering, scope: &mut Scope, actor: &ir::PlayerSet) -> Lowered<()> {
    // The engine reads each condition of a resolution before it applies an
    // earlier effect, except across a draw. A later "if ..., you win" could
    // then test the old state.
    if !earlier_effects_are_staged(scope) {
        return Err(lowering.field("actor", |lowering| {
            lowering.refuse(
                "PlayerSet",
                actor,
                NodeCapability::Engine("game win after an effect"),
            )
        }));
    }
    let player = single_actor(lowering, scope, actor)?;
    apply(scope, ActionKind::WinGame, vec![player], 1);
    Ok(())
}

/// True if the body has no effect yet, or only draws and life changes that
/// include a draw: the resolution cursor commits those before its next read.
/// The work is linear in the operations of this body.
fn earlier_effects_are_staged(scope: &Scope) -> bool {
    let (mut draws, mut lives, mut other) = (false, false, false);
    let mut pending: Vec<&Operation> = scope.emitter.effects().collect();
    while let Some(operation) = pending.pop() {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            pending.extend(then_operations.iter().chain(else_operations));
        } else if let Operation::ProposeEvent { kind, .. } = operation {
            draws |= *kind == ProposalKind::Draw;
            lives |= *kind == ProposalKind::LifeChange;
            other |= !matches!(kind, ProposalKind::Draw | ProposalKind::LifeChange);
        } else {
            // Only a plain read is safe. An operation that this list does not
            // name counts as an effect.
            other |= !matches!(
                operation,
                Operation::ConstInt { .. }
                    | Operation::ConstBool { .. }
                    | Operation::ConstSubtype { .. }
                    | Operation::LoadCapture { .. }
                    | Operation::AsObjectSet { .. }
                    | Operation::AsTarget { .. }
                    | Operation::CheckedSubtractFloorZero { .. }
                    | Operation::CheckedDivide { .. }
                    | Operation::CheckedNegate { .. }
                    | Operation::IntegerFunction { .. }
                    | Operation::ValidateTarget { .. }
                    | Operation::Query { .. }
                    | Operation::Select { .. }
                    | Operation::SelectMatching { .. }
                    | Operation::AggregateObjects { .. }
                    | Operation::ResolveRegion { .. }
                    | Operation::CompareInt { .. }
                    | Operation::CheckedAdd { .. }
                    | Operation::CheckedSubtract { .. }
                    | Operation::CheckedMultiply { .. }
            );
        }
    }
    !other && (draws || !lives)
}

/// "Exchange control of A and B" (CR 701.12b). The action takes the set of
/// the two objects; an illegal target leaves fewer than two.
fn exchange_control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    first: &ir::ObjectRef,
    second: &ir::ObjectRef,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let Some(pair) = exchanged_pair(scope, first, second) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(
                "control exchange of objects that are not announced targets or the source",
            ),
        ));
    };
    apply(scope, ActionKind::ExchangeControl, vec![pair], 2);
    Ok(())
}

fn exchanged_pair(
    scope: &mut Scope,
    first: &ir::ObjectRef,
    second: &ir::ObjectRef,
) -> Option<Register> {
    // "Two target permanents": both members of one announced group.
    if let (
        ir::ObjectRef::Target { slot, index: 0 },
        ir::ObjectRef::Target {
            slot: other,
            index: 1,
        },
    ) = (first, second)
        && slot.0 == other.0
    {
        return scope
            .bindings
            .group(slot.0)
            .filter(|group| group.permanent && group.maximum == 2)
            .map(|group| group.objects);
    }
    let ir::ObjectRef::Target { slot, index: 0 } = second else {
        return None;
    };
    let second = permanent_target(scope, slot.0)?;
    let first = if let ir::ObjectRef::Target {
        slot: other,
        index: 0,
    } = first
    {
        if other.0 == slot.0 {
            return None;
        }
        let target = permanent_target(scope, other.0)?;
        target_object(scope, target)
    } else if matches!(first, ir::ObjectRef::Source) && scope.resolution != Resolution::Spell {
        // A permanent's ability names the permanent. A spell is not one.
        scope.source_object()?
    } else {
        return None;
    };
    let second = target_object(scope, second);
    let pair = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: pair,
        selector: SelectorKind::ObjectsFromPair,
        inputs: vec![first, second],
        maximum: 2,
    });
    Some(pair)
}

fn permanent_target(scope: &Scope, slot: u16) -> Option<Register> {
    scope
        .bindings
        .target(slot, 0)
        .filter(|target| target.permanent && target.register.value_type == ValueType::Target)
        .map(|target| target.register)
}

pub(super) fn target_object(scope: &mut Scope, target: Register) -> Register {
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    object
}

/// "Skip your next turn" and its relatives. A skip waits for its occurrence
/// (CR 614.10a).
fn skip(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    part: ir::SkippedPart,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    let player = single_actor(lowering, scope, actor)?;
    let part = match part {
        ir::SkippedPart::Turn => TurnSkipPart::Turn,
        ir::SkippedPart::UntapStep => TurnSkipPart::UntapStep,
        ir::SkippedPart::DrawStep => TurnSkipPart::DrawStep,
        ir::SkippedPart::CombatPhase => TurnSkipPart::CombatPhase,
        ir::SkippedPart::CombatPhaseThisTurn => TurnSkipPart::CombatPhaseThisTurn,
        ir::SkippedPart::AllCombatPhasesNextTurn => TurnSkipPart::AllCombatPhasesNextTurn,
    };
    let count = match times {
        None => 1,
        Some(expr) => lowering.field("times", |lowering| {
            let ir::Expr::Constant(value) = expr else {
                return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("skip count")));
            };
            if (1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value) {
                Ok(*value)
            } else {
                Err(lowering.refuse("Expr", expr, NodeCapability::Slot("skip count")))
            }
        })?,
    };
    let part = scope.emitter.constant(i64::from(part.tag()));
    let count = scope.emitter.constant(count);
    apply(
        scope,
        ActionKind::SkipTurnPart,
        vec![player, part, count],
        1,
    );
    Ok(())
}

/// The most phases that one instruction adds.
const MAXIMUM_ADDED_PHASES: i64 = 8;

/// "After this main phase, there are two additional combat phases" (CR
/// 500.8). The phases are of the current turn, whoever gets them. The engine
/// adds combat and main phases after the current phase.
///
/// Work: one action for each added phase, at most `MAXIMUM_ADDED_PHASES`.
pub(super) fn add_phases(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    use ir::{AddedPhases, TurnPartAnchor};

    let ir::Operation::AddPhases {
        actor,
        phases,
        count,
        at_start,
        anchor,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if !matches!(
        actor,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController | ir::PlayerRef::Active)
    ) {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("phases added for another player"),
        ));
    }
    if at_start.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("effect at the start of an added phase"),
        ));
    }
    let added = match (phases, anchor) {
        (AddedPhases::Combat, Some(TurnPartAnchor::AfterCurrentPhase)) => AddedPhaseSet::Combat,
        (AddedPhases::Combat, Some(TurnPartAnchor::AfterCurrentMainPhase)) => {
            AddedPhaseSet::CombatAfterMain
        }
        (AddedPhases::CombatAndMain, Some(TurnPartAnchor::AfterCurrentMainPhase)) => {
            AddedPhaseSet::CombatAndMain
        }
        (AddedPhases::Beginning | AddedPhases::Upkeep | AddedPhases::End, _) => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("added beginning, upkeep or end"),
            ));
        }
        (
            AddedPhases::Combat | AddedPhases::CombatAndMain,
            None
            | Some(
                TurnPartAnchor::AfterCurrentStep
                | TurnPartAnchor::AfterCurrentPhase
                | TurnPartAnchor::AfterFirstCombat
                | TurnPartAnchor::AfterSecondMainPhase,
            ),
        ) => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("place of an added phase other than after this one"),
            ));
        }
    };
    let count = if let ir::Expr::Constant(count) = count
        && (1..=MAXIMUM_ADDED_PHASES).contains(count)
    {
        *count
    } else {
        return Err(lowering.refuse(
            "Expr",
            count,
            NodeCapability::Engine("computed number of added phases"),
        ));
    };
    for _ in 0..count {
        let added = scope.emitter.constant(i64::from(added.tag()));
        apply(scope, ActionKind::AddTurnPhases, vec![added], 1);
    }
    Ok(())
}

/// "After this phase, there is an additional combat phase" (CR 500.8).
fn additional_phase(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    phases: ir::AddedPhases,
) -> Lowered<()> {
    controller_acts(lowering, operation, actor)?;
    let phases = match phases {
        ir::AddedPhases::Combat => AddedPhaseSet::Combat,
        ir::AddedPhases::CombatAndMain => AddedPhaseSet::CombatAndMain,
        ir::AddedPhases::Beginning | ir::AddedPhases::Upkeep | ir::AddedPhases::End => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("added beginning, upkeep or end"),
            ));
        }
    };
    let phases = scope.emitter.constant(i64::from(phases.tag()));
    apply(scope, ActionKind::AddTurnPhases, vec![phases], 1);
    Ok(())
}
