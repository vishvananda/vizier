use super::ir;

/// Read the operands of the deployed exile receipt and cast procedure.
pub(in crate::oracle_node) fn energy_cast_fact(
    operation: &ir::Operation,
    result: u32,
) -> Option<super::super::bindings::EnergyCastFact> {
    use super::super::bindings::EnergyCastFact;
    if let ir::Operation::Keyword { actor, action } = operation {
        return super::super::keyword_action::energy_cast_fact(actor, action);
    }
    if let ir::Operation::ExileLibraryUntil {
        actor: ir::PlayerRef::AbilityController,
        library: ir::PlayerRef::AbilityController,
        stop:
            ir::ExileLibraryStop::Matching {
                count: ir::Expr::Constant(1),
                filter: ir::ObjectFilter::Not(excluded),
            },
    } = operation
        && matches!(
            excluded.as_ref(),
            ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
        )
    {
        return Some(EnergyCastFact::ExileNonland(result));
    }
    if let ir::Operation::PlayCards {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action: ir::CardPlayAction::CastSpell,
        cards: ir::ObjectSet::ExileUntilMatches(receipt),
        count: ir::Count::Exactly(ir::Expr::Constant(1)),
        terms,
        group: None,
    } = operation
        && let ir::PlayTerms {
            limit: None,
            during: None,
            cost: ir::PlayCost::Alternate(ir::Operand::Cost(cost)),
            spend_as: None,
            into_exile: false,
            condition: None,
            effects,
            flash: false,
            may_look: false,
            then: None,
            face_down: None,
            cast_filter: None,
        } = terms.as_ref()
        && effects.is_empty()
        && matches!(
            cost.parts.as_slice(),
            [ir::CostPart::EnergyEqualToOwnManaValue]
        )
    {
        return Some(EnergyCastFact::CastForEnergy(receipt.0));
    }
    None
}
