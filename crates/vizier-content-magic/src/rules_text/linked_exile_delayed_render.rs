use crate::{AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog};
use vizier_rules::{ActionKind, LinkedExileProcedureKind};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, ability_activation_prefix};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("delayed linked-exile group");
    if !ability.targets.is_empty() || !ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    let [recipient, mode] = decoder.unique_action(ActionKind::ManageLinkedExile)? else {
        return Err(invalid());
    };
    if program.parameters.as_slice() != [*recipient]
        || LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?)
            != Some(LinkedExileProcedureKind::ReturnAtNextEndStep)
        || !catalog
            .linked_ability_pair(ability.id)
            .and_then(|id| catalog.ability(id))
            .is_some_and(|pair| {
                crate::linked_exile_schedule::is_delayed_linked_exile_return(catalog, pair)
            })
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile enchanted creature and all Auras attached to it. At the beginning of the next end step, return that card to the battlefield under its owner's control. If you do, return the other cards exiled this way to the battlefield under their owners' control attached to that creature.");
    Ok(output.finish())
}
