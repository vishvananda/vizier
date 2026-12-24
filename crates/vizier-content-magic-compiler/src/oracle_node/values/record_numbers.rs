//! Numbers that a record of the turn or of the game answers.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};

/// "The second time this ability has resolved this turn": the record names the
/// ability and its source object, so only a resolving ability reads it.
pub(super) fn resolutions(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    match scope.resolution {
        Resolution::Activated | Resolution::Triggered => {}
        Resolution::Spell | Resolution::Other => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("resolutions outside a frame of one ability"),
            ));
        }
    }
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::AbilityResolutionsThisTurn,
        inputs: Vec::new(),
    });
    Ok(out)
}
