//! Render the face's typed sneak cost before its other abilities.
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken,
};
use crate::{DefinitionCatalog, FaceDefId};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    id: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = catalog.face(id) else {
        return;
    };
    let Some(cost) = face.sneak_cost else {
        return;
    };
    let Some(cost) = catalog.cost(cost) else {
        report.errors.push(RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.sneak".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered sneak cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Sneak ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Sneak(id),
        tokens,
    });
}
