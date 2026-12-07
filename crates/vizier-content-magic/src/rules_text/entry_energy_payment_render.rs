use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape(
            "entry energy payment and reflexive creature damage",
        )
    };
    if !crate::player_counter_payment::valid_parent(ability, catalog) {
        return Err(invalid());
    }
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let count = payment
        .preparation_program
        .and_then(|id| catalog.program(id))
        .and_then(crate::player_counter_payment::gain_amount)
        .ok_or_else(invalid)?;
    let crate::ResolutionPaymentCost::PlayerCounters { minimum: 1, .. } = payment.cost else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, you get ");
    output.text("{E}".repeat(count as usize));
    output.text(". Then you may pay one or more {E}. When you do, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals that much damage to each other creature.");
    Ok(output.finish())
}
