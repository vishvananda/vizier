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
    let Some(cost_id) = face.converted_cast_cost else {
        return;
    };
    let Some(cost) = catalog.cost(cost_id) else {
        report.errors.push(RulesTextError {
            card: face.card,
            ability: None,
            mechanic: Some("casting.more_than_meets_the_eye".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered converted casting cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("More Than Meets the Eye ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    let position = face
        .converted_cast_ordinal
        .and_then(|ordinal| {
            report.blocks.iter().position(|block| {
                let block_ordinal = match &block.source {
                    RulesTextBlockSource::Ability(id) => {
                        catalog.ability(*id).map(|ability| ability.ordinal)
                    }
                    RulesTextBlockSource::AbilityGroup(ids) => ids
                        .iter()
                        .filter_map(|id| catalog.ability(*id))
                        .map(|ability| ability.ordinal)
                        .min(),
                    RulesTextBlockSource::IntrinsicKeywords(ids) => face
                        .keywords
                        .iter()
                        .zip(&face.keyword_ordinals)
                        .filter_map(|(id, ordinal)| ids.contains(id).then_some(*ordinal))
                        .min(),
                    _ => None,
                };
                block_ordinal.is_some_and(|position| position >= ordinal)
            })
        })
        .unwrap_or(report.blocks.len());
    report.blocks.insert(
        position,
        RulesTextBlock {
            source: RulesTextBlockSource::ConvertedCast(face_id),
            tokens,
        },
    );
}
