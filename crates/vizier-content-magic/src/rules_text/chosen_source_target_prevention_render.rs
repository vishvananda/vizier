use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType, TargetPredicate};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one creature target for chosen-source prevention",
        ));
    };
    let creature_type = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::SemanticTokenKind::CardType,
        ))?;
    if ability.activation.is_none()
        || !matches!(
            &target.predicate,
            TargetPredicate::PermanentTypes(types) if types.as_slice() == [creature_type]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "chosen-source prevention target",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("The next time a source of your choice would deal damage to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" this turn, prevent that damage.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
