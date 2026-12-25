use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderReport, RulesTextToken};
use crate::{CardDeckRestriction, CardDefinition, PartnerAbility};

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
    for restriction in &card.deck_restrictions {
        let text = match restriction {
            CardDeckRestriction::Partner(form) => partner_keyword(*form).map(str::to_owned),
            CardDeckRestriction::CommanderPair(pairing) => Some(format!(
                "{}If this card is your commander, a {} card can also be your commander.",
                if pairing.eligible {
                    "This card can be your commander. "
                } else {
                    ""
                },
                pairing.character.name()
            )),
            CardDeckRestriction::CommanderDeck(allowance) => Some(allowance.sentence()),
            CardDeckRestriction::RequiresAnte
            | CardDeckRestriction::CopyLimit(_)
            | CardDeckRestriction::AttractionLights(_)
            | CardDeckRestriction::CanBeCommander
            | CardDeckRestriction::UnlimitedCopies => None,
        };
        if let Some(text) = text {
            report.blocks.push(RulesTextBlock {
                source: RulesTextBlockSource::CommanderPermission(card.id),
                tokens: vec![RulesTextToken::Text(text)],
            });
        }
    }
}

/// The printed keyword of a partner ability that is only a permission.
/// "Partner with" also is a triggered ability, whose text names it.
const fn partner_keyword(form: PartnerAbility) -> Option<&'static str> {
    match form {
        PartnerAbility::Partner => Some("Partner"),
        PartnerAbility::CharacterSelect => Some("Partner\u{2014}Character select"),
        PartnerAbility::FatherAndSon => Some("Partner\u{2014}Father & son"),
        PartnerAbility::FriendsForever => Some("Partner\u{2014}Friends forever"),
        PartnerAbility::Survivors => Some("Partner\u{2014}Survivors"),
        PartnerAbility::With(_) => None,
        PartnerAbility::ChooseBackground => Some("Choose a Background"),
        PartnerAbility::DoctorsCompanion => Some("Doctor's companion"),
    }
}
