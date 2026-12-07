//! An entry draw's typed program binds payment and actual draw history.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("converge entry draw");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let discard_count = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::If {
                then_operations, ..
            } = operation
            else {
                return None;
            };
            match then_operations.first()? {
                Operation::ConstInt { value, .. } => Some(*value),
                _ => None,
            }
        })
        .ok_or_else(invalid)?;
    if discard_count <= 0 || *program != crate::converge_entry_draw_program::program(discard_count)
    {
        return Err(invalid());
    }
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.subject != crate::TriggerSubject::Source
        || trigger.event != crate::TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.captures != [crate::TriggerCapture::ZoneChangePredecessor]
        || !ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    {
        return Err(invalid());
    }
    let mechanic = &catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?
        .external_id;
    let mut output = TokenBuilder::default();
    if mechanic == "converge.entry_draw" {
        output.text("Converge — ");
    }
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, you may draw X cards, where X is the number of colors of mana spent to cast this spell. If you draw one or more cards this way, discard ");
    if discard_count == 1 {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(discard_count),
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
    }
    Ok(output.finish())
}
