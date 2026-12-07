use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "sacrificed-creatures power damage program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [target, objects, source] =
        decoder.unique_action(ActionKind::DealSacrificedPowerDamageAndExile)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrificed-creatures power damage action operands",
        ));
    };
    if target.value_type != ValueType::Target
        || objects.value_type != ValueType::ObjectSet
        || source.value_type != ValueType::Object
        || ability.targets.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrificed-creatures power damage action",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("This artifact deals X damage to any target, where X is the total power of the creatures sacrificed this way, then exile this artifact and those creature cards.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
