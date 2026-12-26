//! "You have protection from ..." (rule 702.16). The program states the
//! quality as the protection of a permanent does, then names the player.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::emit::Emitter;
use super::super::keyword;

pub(super) fn program(lowering: &mut Lowering, protection: &ir::Protection) -> Lowered<Program> {
    let names_player = Operation::EmitRestriction {
        kind: RestrictionKind::ControllerHasProtection,
        inputs: Vec::new(),
    };
    if let ir::Protection::Players(players) = protection
        && matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    {
        let mut emitter = Emitter::default();
        emitter.push(names_player);
        return Ok(emitter.finish(ProgramKind::ContinuousContribution));
    }
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    } = protection
    else {
        return Err(lowering.refuse(
            "Protection",
            protection,
            NodeCapability::Engine("player protection of this form"),
        ));
    };
    let mut program = keyword::object_protection(lowering, filter, keyword::Sources::Any)?;
    let end = program.operations.len().saturating_sub(1);
    program.operations.insert(end, names_player);
    Ok(program)
}
