//! "Beam me up {cost}" (the reminder text of the keyword): the owner casts the
//! instant or sorcery from their graveyard for the cost and returns a creature
//! they control to its owner's hand, and the spell is then exiled. The engine
//! part is the graveyard cast of flashback; the face keeps its own keyword.
//!
//! Work: one test of the cost.

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::mechanic::Parameters;
use super::mechanic_cast::{self, NodeDeclaration};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let cost = mechanic_cast::declared_cost(lowering, ability, parameters)?;
    if cost.symbols.contains(&crate::ManaSymbol::Variable) {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("an announced X in a graveyard casting cost"),
        ));
    }
    Ok(mechanic_cast::declared(
        "Beam me up",
        NodeDeclaration::BeamMeUp(cost),
        Vec::new(),
    ))
}
