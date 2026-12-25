//! What may stand beside a copy of an observed stack object.
//!
//! The engine makes the copies, and asks for their new targets, only when the
//! copy is the one effect that the resolution gives, beside the record of a use
//! limit. Conditions and the
//! branches that exclude each other can surround it, and a resolution payment
//! can come before it. The copy of each new target commits no payment.
//!
//! Work: linear in the program.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::casualty::is_marked_copy_program;
use vizier_rules::choice_prefix::read_only;
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
    inspect_invocations, register_flow,
};

use super::{Lowered, Lowering, NodeCapability, Scope, ir};
use crate::gather::Gather as _;

pub(super) fn admit(
    lowering: &mut Lowering,
    scope: &Scope,
    body: &ir::Program,
    program: &Program,
) -> Lowered<()> {
    let gap = if scope.activated_stack_read {
        (*program != crate::compiler_copy_activation::program()).then_some("observed copy")
    } else if scope.controller_sacrifice.is_some()
        || scope.object_choice.is_some()
        || scope.number_choice.is_some()
    {
        // These stages apply the effects themselves and cannot then ask for
        // the targets of a copy.
        Some("a copy of an observed spell after a sacrifice or a choice")
    } else if scope.payment.is_some() && scope.payment_alternate.is_some() {
        Some("a copy of an observed spell after a payment with another branch")
    } else {
        let sites = inspect_invocations(program);
        let objects: Vec<_> = program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == ValueType::Object)
            .copied()
            .gather();
        // "Do this only once each turn" records its use with the copy. The
        // engine does so for one copy, not for a copy for each recipient.
        let marks = |kind| kind == ActionKind::TakeAbilityAction;
        let each = sites
            .actions
            .iter()
            .any(|site| site.kind == ActionKind::CopyStackObjectForEach);
        let beside_ok = !each
            && scope.payment.is_none()
            && scope.observed_stack_object.is_some()
            && is_beside_copy_program(program);
        if !(sites.actions_are_isolated || is_marked_copy_program(program) || beside_ok)
            || sites.actions.iter().any(|site| {
                !matches!(
                    site.kind,
                    ActionKind::CopyStackObject | ActionKind::CopyStackObjectForEach
                ) && (each || !marks(site.kind))
            })
        {
            Some("another effect beside a copy of an observed spell")
        } else if scope.payment.is_some() && each {
            Some("a copy for each new target after a payment")
        } else if reads_another_object(scope, &objects) {
            // Another object parameter reads another object.
            Some("a second read of the cast spell beside its copy")
        } else {
            None
        }
    };
    match gap {
        Some(gap) => Err(lowering.refuse("Program", body, NodeCapability::Engine(gap))),
        None => Ok(()),
    }
}

/// Whether a triggered-ability program holds one copy of an observed stack
/// object beside only use marks and non-waiting counter, life, or draw
/// proposals (rules 603.2h and 608.2c).
pub(super) fn is_beside_copy_program(program: &Program) -> bool {
    program.kind == ProgramKind::TriggerResolution
        && inspect_invocations(program)
            .actions
            .iter()
            .any(|site| site.kind == ActionKind::CopyStackObject)
        && admits_beside_copy(&program.operations, 0).is_some_and(|copies| copies <= 1)
}

/// Whether `operations` contain at most one `CopyStackObject` on any path
/// beside only use marks and non-waiting proposals that do not allocate object
/// identities or move the observed spell.
///
/// Returns the maximum copy count across paths starting from `copies`.
fn admits_beside_copy(operations: &[Operation], mut copies: u8) -> Option<u8> {
    for operation in operations {
        copies = admit_beside_op(operation, copies)?;
    }
    Some(copies)
}

fn admit_beside_op(operation: &Operation, copies: u8) -> Option<u8> {
    match operation {
        Operation::ApplyAction { kind, .. } => {
            if *kind == ActionKind::CopyStackObject {
                (copies == 0).then_some(1)
            } else if *kind == ActionKind::TakeAbilityAction || kind.is_resolving_spell_exit() {
                Some(copies)
            } else {
                None
            }
        }
        Operation::ProposeEvent { kind, .. } => {
            let allowed = match kind {
                ProposalKind::CounterChange | ProposalKind::LifeChange => true,
                ProposalKind::Draw => copies > 0,
                ProposalKind::Damage
                | ProposalKind::ZoneMove
                | ProposalKind::CreateToken
                | ProposalKind::CreateTokenCopy
                | ProposalKind::Discard
                | ProposalKind::TapState
                | ProposalKind::Reveal
                | ProposalKind::RecordChosenValue
                | ProposalKind::DestroyObjects => false,
            };
            allowed.then_some(copies)
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            let then_copies = admits_beside_copy(then_operations, copies)?;
            let else_copies = admits_beside_copy(else_operations, copies)?;
            Some(then_copies.max(else_copies))
        }
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::Return
        | Operation::Fail { .. } => Some(copies),
        Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::Choose { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. } => None,
    }
}

/// A spell copies itself as its last instruction: the choice of new targets
/// for the copy does not evaluate the program again.
pub(super) fn admit_resolving(
    lowering: &mut Lowering,
    body: &ir::Program,
    program: &Program,
) -> Lowered<()> {
    if ends_with_the_copy(&program.operations, false).is_some() {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("an instruction beside a copy of the resolving spell"),
    ))
}

/// `dirty` says that an effect followed the last choice. The result says it
/// for the end of the block. It is `None` if a copy of the resolving spell is
/// not the last instruction, or if an effect of the same step stands before
/// it.
fn ends_with_the_copy(operations: &[Operation], mut dirty: bool) -> Option<bool> {
    let mut copied = false;
    for operation in operations {
        if matches!(operation, Operation::Return) {
            continue;
        }
        if copied {
            return None;
        }
        if let Operation::ApplyAction {
            kind: ActionKind::CopyResolvingSpell,
            ..
        } = operation
        {
            if dirty {
                return None;
            }
            copied = true;
        } else if let Operation::PayCost { .. } | Operation::Choose { .. } = operation {
            dirty = false;
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            let then = ends_with_the_copy(then_operations, dirty)?;
            let otherwise = ends_with_the_copy(else_operations, dirty)?;
            dirty = then || otherwise;
            copied = holds_the_copy(operation);
        } else {
            let other = operation;
            if holds_the_copy(other) {
                return None;
            }
            dirty |= !read_only(other);
        }
    }
    Some(dirty)
}

fn holds_the_copy(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CopyResolvingSpell,
            ..
        }
    ) || register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(holds_the_copy))
}

/// Whether an object parameter reads something that the copy does not bind.
/// The observed spell takes the one captured object, so it comes first and
/// only the source can follow it. A copy of a target captures nothing: its
/// parameters are the announced stack objects and the source.
fn reads_another_object(scope: &Scope, objects: &[Register]) -> bool {
    let source = scope.bindings.bound_source_object();
    match (scope.observed_stack_object, objects) {
        (Some(observed), [first, rest @ ..]) => {
            *first != observed || rest.iter().any(|object| Some(*object) != source)
        }
        (Some(_), []) => true,
        (None, objects) => objects.iter().any(|object| {
            Some(*object) != source && !scope.bindings.stack_targets.contains(object)
        }),
    }
}
