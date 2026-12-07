//! Render the conditional permission from its typed additional mana cost.
use super::{fragments::TokenBuilder, token::RulesTextToken};
use crate::{AbilityDefinition, AdditionalCostDefinition, ManaCostExpr};
pub(super) fn append_cost(output: &mut TokenBuilder, mana: &ManaCostExpr) {
    output.text("Pay ");
    output.extend(mana.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
}
pub(super) fn append_prefix(output: &mut TokenBuilder, ability: &AbilityDefinition) -> bool {
    let [AdditionalCostDefinition::Flash(mana)] = ability.additional_costs.as_slice() else {
        return false;
    };
    output.text("You may cast this spell as though it had flash if you pay ");
    output.extend(mana.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    output.text(" more to cast it.\n");
    true
}
