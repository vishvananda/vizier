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
    let Some(cost_id) = face.harmonize_cost else {
        return;
    };
    let Some(cost) = catalog.cost(cost_id) else {
        report.errors.push(RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.graveyard_power_cost".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered harmonize cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Harmonize ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Harmonize(face_id),
        tokens,
    });
}
