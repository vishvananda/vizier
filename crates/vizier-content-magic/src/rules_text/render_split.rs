use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextRenderer, RulesTextToken,
};
use crate::CardDefinition;

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    card: &CardDefinition,
) -> RulesTextRenderReport {
    let mut report = RulesTextRenderReport {
        blocks: Vec::new(),
        errors: Vec::new(),
    };
    for (index, face_id) in card.faces.iter().take(2).copied().enumerate() {
        if index > 0 {
            report.blocks.push(RulesTextBlock {
                source: RulesTextBlockSource::SplitDivider(card.id),
                tokens: vec![RulesTextToken::Text("//".to_owned())],
            });
        }
        let face_report = renderer.render_face(card.id, face_id);
        report.blocks.extend(face_report.blocks);
        report.errors.extend(face_report.errors);
    }
    report
}
