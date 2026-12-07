//! Render the printed alternative cost instead of its implicit enchant ability.
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityTrait, DefinitionCatalog, FaceDefId};

pub(super) fn block(
    catalog: &DefinitionCatalog,
    id: FaceDefId,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = catalog
        .face(id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("bestow face"))?;
    let cost = face
        .bestow_cost
        .and_then(|cost| catalog.cost(cost))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("bestow cost"))?;
    let ability = face
        .abilities
        .iter()
        .copied()
        .find(|id| {
            catalog
                .ability(*id)
                .is_some_and(|ability| ability.traits.contains(&AbilityTrait::AuraSpell))
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "bestow enchant ability",
        ))?;
    let mut tokens = vec![RulesTextToken::Text("Bestow ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(ability),
        tokens,
    })
}
