use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerPlayer,
};

use super::decode::ProgramDecoder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let symbols = super::cycling_render::mana_symbols(catalog, ability)?;
    ProgramDecoder::new(super::misc_render::resolution_program(catalog, ability)?)?
        .search_library_to_hand()?;
    let choice = ability.resolution_object_choice.as_ref().ok_or(
        RulesTextErrorKind::InvalidProgramShape("typecycling library choice"),
    )?;
    let TargetPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typecycling card predicate",
        ));
    };
    if *zone != AbilityZone::Library
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typecycling choice bounds",
        ));
    }
    let label = match (
        card_types.as_slice(),
        required_supertypes.as_slice(),
        required_subtypes.as_slice(),
    ) {
        ([], [], [subtype]) => catalog
            .registries
            .subtypes
            .get(*subtype)
            .map(|entry| entry.external_id.clone()),
        ([card_type], [], []) => catalog
            .registries
            .card_types
            .get(*card_type)
            .map(|entry| entry.external_id.clone()),
        ([card_type], [supertype], [])
            if catalog
                .registries
                .card_types
                .get(*card_type)
                .is_some_and(|entry| entry.external_id == "Land")
                && catalog
                    .registries
                    .supertypes
                    .get(*supertype)
                    .is_some_and(|entry| entry.external_id == "Basic") =>
        {
            Some("Basic land".to_owned())
        }
        _ => None,
    }
    .ok_or(RulesTextErrorKind::InvalidProgramShape(
        "one typecycled card type",
    ))?;
    let article = super::fragments::indefinite_article_for_text(&label);
    let mut tokens = vec![RulesTextToken::Text(format!("{label}cycling "))];
    tokens.extend(symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(symbols.into_iter().map(RulesTextToken::ManaSymbol));
        tokens.push(RulesTextToken::Text(format!(
            ", Discard this card: Search your library for {article}{label} card, reveal it, put it into your hand, then shuffle.)"
        )));
    }
    Ok(tokens)
}
