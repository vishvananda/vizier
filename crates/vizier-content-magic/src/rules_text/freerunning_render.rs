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
    let Some(freerunning) = &face.freerunning_cost else {
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Freerunning".to_owned())];
    {
        let cost_id = *freerunning;
        let Some(cost) = catalog.cost(cost_id) else {
            report.errors.push(RulesTextError {
                card: face.card,
                ability: None,
                mechanic: Some("casting.freerunning".to_owned()),
                kind: RulesTextErrorKind::InvalidProgramShape("registered freerunning cost"),
            });
            return;
        };
        if face.freerunning_additional_costs.is_empty() {
            tokens.push(RulesTextToken::Text(" ".to_owned()));
            tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
        } else {
            let Ok(parts) = super::fragments::additional_cost_tokens(
                catalog,
                &face.freerunning_additional_costs,
            ) else {
                report.errors.push(RulesTextError {
                    card: face.card,
                    ability: None,
                    mechanic: Some("casting.freerunning".to_owned()),
                    kind: RulesTextErrorKind::InvalidProgramShape("freerunning cost parts"),
                });
                return;
            };
            tokens.push(RulesTextToken::Text("—".to_owned()));
            tokens.extend(parts);
            tokens.push(RulesTextToken::Text(".".to_owned()));
        }
    }
    let position = face
        .freerunning_ordinal
        .and_then(|ordinal| {
            report.blocks.iter().position(|block| {
                super::render_keyword_interleave::face_block_ordinal(catalog, face, &block.source)
                    .is_some_and(|position| position >= ordinal)
            })
        })
        .unwrap_or(report.blocks.len());
    report.blocks.insert(
        position,
        RulesTextBlock {
            source: RulesTextBlockSource::Freerunning(face_id),
            tokens,
        },
    );
}
