//! Bounded recruitment is rendered from its choice predicate and shared movement IR.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerPlayer,
};
use vizier_rules::RegionKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bounded library recruitment");
    let choice = ability
        .resolution_object_choice
        .as_ref()
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || !ability.resolution_objects.is_empty()
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return Err(invalid());
    }
    let TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
        zone: AbilityZone::Library,
        card_types,
        required_subtypes,
        maximum_mana_value,
    } = &choice.predicate
    else {
        return Err(invalid());
    };
    let [subtype] = required_subtypes.as_slice() else {
        return Err(invalid());
    };
    let noun = if let [kind] = card_types.as_slice() {
        catalog
            .registries
            .card_types
            .get(*kind)
            .ok_or_else(invalid)?
            .external_id
            .as_str()
    } else {
        let mut permanent_types = crate::MAGIC_PERMANENT_CARD_TYPES
            .into_iter()
            .map(|kind| {
                catalog
                    .registries
                    .card_types
                    .id_for(kind)
                    .ok_or_else(invalid)
            })
            .collect::<Result<Vec<_>, _>>()?;
        permanent_types.sort_by_key(|id| id.index());
        if card_types != &permanent_types {
            return Err(invalid());
        }
        "permanent"
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    super::selected_movement_decode::validate(program, RegionKind::Library, true)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    let subtype_name = catalog
        .registries
        .subtypes
        .get(*subtype)
        .ok_or_else(invalid)?
        .external_id
        .as_str();
    let article = super::fragments::indefinite_article_for_text(subtype_name);
    output.text(format!("Search your library for {article}"));
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(format!(" {} card with mana value {maximum_mana_value} or less, put it onto the battlefield, then shuffle.", noun.to_lowercase()));
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
