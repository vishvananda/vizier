//! The second and later continuous creations of one ability (rules 608.2c,
//! 611.2c and 613.7).
//!
//! Each creation captures its subject and values in its own range of tags,
//! so the engine creates only the contributions of that instruction, in the
//! printed order. A resolution applies each instruction before it evaluates
//! the next one, so a later creation reads what the earlier ones changed
//! (rules 608.2c and 608.2h).
//!
//! Work: one pass over the contributions of the ability.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::continuous_group::{
    affected_capture, continuous_group, continuous_group_tag,
};
use vizier_rules::{CaptureSpec, ContributionKind, Operation, Program};

use super::{AFFECTED, Change, Emission, Lowered, Lowering, NodeCapability, Scope};

/// The affected capture of the next creation.
pub(super) fn next(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    changes: &[Change],
) -> Lowered<CaptureSpec> {
    let mut refuse =
        |slot| Err(lowering.refuse("Operation", operation, NodeCapability::Slot(slot)));
    // The conditional keyword moves before its creation. A later creation
    // would change the program that the move reads.
    if scope.conditional_keyword.is_some() {
        return refuse("second continuous effect");
    }
    // A contribution without an affected capture belongs to every creation.
    if scope
        .continuous
        .iter()
        .any(|program| affected_capture(program).is_none())
    {
        return refuse("second continuous effect subject");
    }
    // The first contribution of an ability names this deadline for all.
    let untap =
        |kind: ContributionKind| kind == ContributionKind::SetBasicLandTypeUntilControllerUntap;
    if scope.continuous.iter().any(|program| emits(program, untap))
        || changes
            .iter()
            .any(|change| matches!(change.kind, Emission::Contribution(kind) if untap(kind)))
    {
        return refuse("second continuous effect duration");
    }
    let last = scope
        .continuous
        .iter()
        .flat_map(|program| &program.captures)
        .map(|capture| continuous_group(capture.tag))
        .max()
        .unwrap_or(0);
    match continuous_group_tag(last + 1) {
        Some(tag) => Ok(CaptureSpec { tag, ..AFFECTED }),
        None => refuse("second continuous effect count"),
    }
}

/// Every contribution of the creation must name its affected capture, or the
/// engine could not tell it from the contributions of the other creations.
pub(super) fn check_contributions(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    programs: &[Program],
    affected: CaptureSpec,
) -> Lowered<()> {
    if programs
        .iter()
        .all(|program| affected_capture(program) == Some(affected.tag))
    {
        Ok(())
    } else {
        Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("second continuous effect subject"),
        ))
    }
}

fn emits(program: &Program, test: impl Fn(ContributionKind) -> bool) -> bool {
    program.operations.iter().any(
        |operation| matches!(operation, Operation::EmitContribution { kind, .. } if test(*kind)),
    )
}
