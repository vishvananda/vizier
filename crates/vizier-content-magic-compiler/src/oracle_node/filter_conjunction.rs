//! Lower a conjunction with the constraints shared by its members.
use super::{Inputs, Lowered, Lowering, ObjectPredicate, ObjectStateFact, Reads, Scope, ir, stack};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filters: &[ir::ObjectFilter],
) -> Lowered<Option<ObjectPredicate>> {
    let members = lowering.each("AllOf", filters, |lowering, filter| {
        if colorless_land(filter, filters, inputs.reads, scope.static_value) {
            return Ok(Some(ObjectPredicate::State(
                ObjectStateFact::LandCouldProduceColorless,
            )));
        }
        if stack::implied_activated_ability(filters, filter) {
            return Ok(None);
        }
        if inputs.reads.stack && stack::targets_only(filters, filter) {
            return Ok(Some(ObjectPredicate::State(ObjectStateFact::OneTarget)));
        }
        super::lower(lowering, scope, inputs, filter)
    })?;
    Ok(super::all(members))
}

/// Only a live land can answer this mana production query (106.7).
fn colorless_land(
    filter: &ir::ObjectFilter,
    parts: &[ir::ObjectFilter],
    reads: Reads,
    static_value: bool,
) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::CouldProduce(symbol) = filter else {
        return false;
    };
    let symbol: &ir::Operand = symbol;
    reads.live_permanents
        && !static_value
        && matches!(symbol, ir::Operand::Vocabulary { family, form }
            if family == "ManaProduceSymbol" && form == "ManaProduceC")
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Land)))
}
