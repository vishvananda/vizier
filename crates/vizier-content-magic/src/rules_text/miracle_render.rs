use crate::{AbilityOwner, AbilitySource, DefinitionCatalog};

use super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let AbilityOwner::Face(face_id) = source.id else {
        return Err(RulesTextErrorKind::MissingFace);
    };
    let face = catalog
        .face(face_id)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let cost_id = face
        .miracle_cost
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered miracle cost",
        ))?;
    let cost = catalog
        .cost(cost_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered miracle cost",
        ))?;
    let mut tokens = vec![RulesTextToken::Text("Miracle ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(tokens)
}
