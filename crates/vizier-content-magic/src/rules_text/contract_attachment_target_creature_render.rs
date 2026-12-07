use vizier_rules::ActionKind;

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, RulesTextToken,
    TargetChooser, TargetPredicate,
};

use super::{
    ProgramDecoder, RulesTextErrorKind, TokenBuilder, ability_activation_prefix, target_phrase,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Aura attachment target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(crate::SemanticTokenKind::CardType),
    )?;
    if ability.kind != AbilityKind::Activated
        || ability.activation.is_none()
        || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
        || target.minimum != 1
        || target.maximum != 1
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura attachment to target creature contract",
        ));
    }
    let [action_target] = decoder.unique_action(ActionKind::AttachSourceToTarget)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Aura attachment action",
        ));
    };
    decoder.require_validated_target(*action_target)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Attach this Aura to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}
