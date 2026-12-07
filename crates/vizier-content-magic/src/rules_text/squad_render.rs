//! Decode squad only when its cost, captures and complete executable program agree.
use super::{RulesTextErrorKind, RulesTextToken};
pub(super) fn render(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::squad_program::valid(ability, catalog) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "squad entry copies",
        ));
    }
    let [crate::TriggerCapture::SquadPayments(cost)] = ability
        .trigger
        .as_ref()
        .expect("validated")
        .captures
        .as_slice()
    else {
        unreachable!("validated squad");
    };
    match cost {
        crate::SquadCost::Mana(cost) => {
            let mut tokens = vec![RulesTextToken::Text("Squad ".to_owned())];
            tokens.extend(super::fragments::mana_cost_tokens(catalog, *cost)?);
            Ok(tokens)
        }
        crate::SquadCost::ExileGraveyard(count) => Ok(vec![RulesTextToken::Text(format!(
            "Squad—Exile {} {} from your graveyard.",
            super::vocabulary::cardinal_word(i64::from(*count))
                .map_or_else(|| count.to_string(), str::to_owned),
            if *count == 1 { "card" } else { "cards" }
        ))]),
    }
}
