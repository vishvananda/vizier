//! Renders suspend from its typed face count and mana cost.

use crate::{DefinitionCatalog, FaceDefId};

use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};

/// Use the routing ability's printed position while rendering its typed face data.
pub(super) fn ability_block(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    match ability.owner {
        crate::AbilityOwner::Face(face) => block(catalog, face),
        crate::AbilityOwner::Token(_) => Err(RulesTextErrorKind::InvalidProgramShape(
            "suspend face owner",
        )),
    }
}

pub(super) fn block(
    catalog: &DefinitionCatalog,
    face_id: FaceDefId,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = catalog
        .face(face_id)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let suspend = face.suspend.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "suspend on source face",
    ))?;
    let Some(cost) = catalog.cost(suspend.cost) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "registered suspend cost",
        ));
    };
    let mut tokens = vec![RulesTextToken::Text(format!(
        "Suspend {}—",
        suspend.time_counters
    ))];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Suspend(face_id),
        tokens,
    })
}
