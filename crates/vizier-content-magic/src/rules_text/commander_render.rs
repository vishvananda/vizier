use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextToken};
use crate::{CardDeckRestriction, CardDefinition};

pub(super) fn append(card: &CardDefinition, report: &mut RulesTextRenderReport) {
    if card
        .deck_restrictions
        .contains(&CardDeckRestriction::CanBeCommander)
    {
        report.blocks.push(RulesTextBlock {
            source: RulesTextBlockSource::CommanderPermission(card.id),
            tokens: vec![
                RulesTextToken::CardName(card.name),
                RulesTextToken::Text(" can be your commander.".to_owned()),
            ],
        });
    }
}
