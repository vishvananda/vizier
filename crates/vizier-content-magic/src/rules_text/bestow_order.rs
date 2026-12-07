use super::{RulesTextBlockSource, RulesTextRenderReport, RulesTextRenderer};
use crate::{AbilityTrait, FaceDefId};

impl RulesTextRenderer<'_> {
    pub(super) fn restore_bestow_keyword_order(
        &self,
        face_id: FaceDefId,
        report: &mut RulesTextRenderReport,
    ) {
        let Some(face) = self.catalog.face(face_id) else {
            return;
        };
        if face.bestow_cost.is_none() {
            return;
        }
        // The Aura spell's ordinal records the printed bestow clause. An
        // intrinsic keyword clause before it already renders before abilities.
        let Some(bestow_ability) = face.abilities.iter().copied().find(|id| {
            self.catalog.ability(*id).is_some_and(|ability| {
                ability.ordinal == 0 && ability.traits.contains(&AbilityTrait::AuraSpell)
            })
        }) else {
            return;
        };
        let Some(bestow_block_index) = report.blocks.iter().position(|block| {
            matches!(block.source, RulesTextBlockSource::Ability(id) if id == bestow_ability)
        }) else {
            return;
        };
        let bestow_block = report.blocks.remove(bestow_block_index);
        let insertion = report
            .blocks
            .iter()
            .position(|block| {
                matches!(
                    block.source,
                    RulesTextBlockSource::IntrinsicKeywords(_)
                        | RulesTextBlockSource::Ability(_)
                        | RulesTextBlockSource::AbilityGroup(_)
                )
            })
            .unwrap_or(report.blocks.len());
        report.blocks.insert(insertion, bestow_block);
    }
}
