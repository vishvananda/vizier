//! Fused execution uses two mandatory ordered bodies, not a printed mode menu.
use super::{
    CurrentRulesTextReport, RulesTextBlock, RulesTextBlockSource, RulesTextRenderer, RulesTextToken,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_current_fused(
        &self,
        name: crate::CardNameId,
        abilities: &[crate::AbilityDefId],
        keywords: &[crate::KeywordAbilityId],
        substitutions: &[super::RulesTextSubstitution],
    ) -> Option<CurrentRulesTextReport> {
        let first = self.catalog.ability(*abilities.first()?)?;
        let crate::AbilityOwner::Face(face) = first.owner else {
            return None;
        };
        let definition = self.catalog.face(face)?;
        let card = self.catalog.card(definition.card)?;
        if card.layout != crate::Layout::Split
            || card.faces.get(2) != Some(&face)
            || definition.name != name
            || definition.abilities != abilities
        {
            return None;
        }
        let mut report = CurrentRulesTextReport {
            blocks: Vec::new(),
            errors: Vec::new(),
        };
        for (index, face) in card.faces.iter().take(2).enumerate() {
            let definition = self.catalog.face(*face)?;
            if index > 0 {
                report.blocks.push(RulesTextBlock {
                    source: RulesTextBlockSource::SplitDivider(card.id),
                    tokens: vec![RulesTextToken::Text("//".to_owned())],
                });
            }
            let current = self.render_current(
                definition.name,
                &definition.abilities,
                keywords,
                substitutions,
            );
            report.blocks.extend(current.blocks);
            report.errors.extend(current.errors);
        }
        Some(report)
    }
}
