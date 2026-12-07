use super::decode::ProgramDecoder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, ActivationTiming, DefinitionCatalog, TargetPredicate,
    TriggerPlayer,
};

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
        RulesTextErrorKind::InvalidProgramShape("transmute library choice"),
    )?;
    if ability
        .activation
        .as_ref()
        .is_none_or(|a| a.timing != ActivationTiming::Sorcery)
        || choice.predicate != TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "transmute activation and choice",
        ));
    }
    let mut tokens = vec![RulesTextToken::Text("Transmute ".to_owned())];
    tokens.extend(symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(symbols.into_iter().map(RulesTextToken::ManaSymbol));
        tokens.push(RulesTextToken::Text(", Discard this card: Search your library for a card with the same mana value as this card, reveal it, put it into your hand, then shuffle. Transmute only as a sorcery.)".to_owned()));
    }
    Ok(tokens)
}
