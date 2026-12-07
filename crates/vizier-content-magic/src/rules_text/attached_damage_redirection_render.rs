use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one any-target group for attached damage redirection",
        ));
    };
    if ability.activation.is_none() || target.predicate != TargetPredicate::Any {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached damage redirection target",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output
        .text("The next 1 damage that would be dealt to enchanted creature this turn is dealt to ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" instead.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
