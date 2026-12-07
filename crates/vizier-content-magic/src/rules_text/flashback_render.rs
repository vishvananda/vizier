use crate::{DefinitionCatalog, FaceDefId};

use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken,
};

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face_id: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(face) = catalog.face(face_id) else {
        return;
    };
    let Some(cost_id) = face.flashback_cost else {
        return;
    };
    let Some(cost) = catalog.cost(cost_id) else {
        report.errors.push(RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.flashback".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered flashback cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Flashback ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Flashback(face_id),
        tokens,
    });
}
