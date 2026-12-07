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
    let Some(mayhem) = &face.mayhem else {
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Mayhem".to_owned())];
    if let Some(cost_id) = mayhem.cost {
        let Some(cost) = catalog.cost(cost_id) else {
            report.errors.push(RulesTextError {
                card: face.card,
                ability: None,
                mechanic: Some("casting.mayhem".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("registered mayhem cost"),
            });
            return;
        };
        tokens.push(RulesTextToken::Text(" ".to_owned()));
        tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    }
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Mayhem(face_id),
        tokens,
    });
}
