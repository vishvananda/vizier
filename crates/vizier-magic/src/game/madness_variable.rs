//! Variable discovery follows the madness cost selected by the resolving instruction.
use super::MagicEngine;
use vizier_core::ObjectId;

pub(super) fn has_variable_cost(engine: &MagicEngine, object: ObjectId) -> Option<bool> {
    let cost = super::madness::cost_id(engine, object, engine.owner(object)?)
        .or_else(|| super::miracle::cost_id(engine, object, engine.owner(object)?))?;
    Some(
        engine
            .pack
            .catalog()
            .cost(cost)?
            .symbols
            .contains(&vizier_content_magic::ManaSymbol::Variable),
    )
}
