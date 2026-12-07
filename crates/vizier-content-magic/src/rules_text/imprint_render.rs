//! Rules text comes from the linked typed program, never a card identity.
use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
    target_zone_card_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "imprint resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [recipient, mode] = decoder.unique_action(vizier_rules::ActionKind::ManageLinkedExile)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked imprint exile",
        ));
    };
    if vizier_rules::LinkedExileProcedureKind::from_operand(decoder.integer(*mode)?)
        != Some(vizier_rules::LinkedExileProcedureKind::ImprintTarget)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "imprint exile mode",
        ));
    }
    decoder.require_validated_target(*recipient)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one imprint target",
        ));
    };
    let mut output = TokenBuilder::default();
    let keywords = match ability.owner {
        crate::AbilityOwner::Face(id) => catalog.face(id).map(|face| &face.keywords),
        crate::AbilityOwner::Token(id) => catalog.token(id).map(|token| &token.keywords),
    };
    if keywords.is_some_and(|keywords| {
        keywords.iter().any(|keyword| {
            catalog
                .registries
                .keywords
                .get(*keyword)
                .is_some_and(|entry| entry.external_id == "Imprint")
        })
    }) {
        output.text("Imprint — ");
    }
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Exile target ");
    output.extend(target_zone_card_phrase(catalog, target, "from")?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn abilities(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Vec<RulesTextToken> {
    let mut output = object_subject(catalog, face, true);
    output.push(RulesTextToken::Text(
        " has all activated abilities of all cards exiled with it.".to_owned(),
    ));
    output
}
