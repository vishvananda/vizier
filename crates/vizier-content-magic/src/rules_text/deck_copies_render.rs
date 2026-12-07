use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextToken};
use crate::{CardDeckRestriction, CardDefinition};

pub(super) fn append(card: &CardDefinition, report: &mut RulesTextRenderReport) {
    if card
        .deck_restrictions
        .contains(&CardDeckRestriction::UnlimitedCopies)
    {
        report.blocks.push(RulesTextBlock {
            source: RulesTextBlockSource::UnlimitedCopies(card.id),
            tokens: vec![
                RulesTextToken::Text("A deck can have any number of cards named ".into()),
                RulesTextToken::LiteralCardName(card.name),
                RulesTextToken::Text(".".into()),
            ],
        });
    }
}
