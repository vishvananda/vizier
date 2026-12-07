//! Redacted inventory from the public fixed-name Conjure action.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::num::NonZeroU32;

use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticNamedConjureKnowledge as Knowledge, SemanticNamedConjuredCard as Fact,
};

use super::proto::{NamedConjuredCard, named_conjured_card};
use super::{Wired, invalid};

pub(super) fn encode(facts: &[Fact]) -> Vec<NamedConjuredCard> {
    facts
        .iter()
        .map(|fact| NamedConjuredCard {
            owner: fact.owner.0,
            definition: fact.definition.index(),
            knowledge: Some(match fact.knowledge {
                Knowledge::Visible(handle) => named_conjured_card::Knowledge::Visible(handle.0),
                Knowledge::Anonymous(count) => {
                    named_conjured_card::Knowledge::Anonymous(count.get())
                }
            }),
        })
        .collect()
}

pub(super) fn decode(facts: Vec<NamedConjuredCard>) -> Wired<Vec<Fact>> {
    facts
        .into_iter()
        .map(|fact| {
            let field = "graph.named_conjured_cards.knowledge";
            let knowledge = match fact.knowledge.ok_or_else(|| invalid(field))? {
                named_conjured_card::Knowledge::Visible(handle) => {
                    Knowledge::Visible(AnalysisHandle(handle))
                }
                named_conjured_card::Knowledge::Anonymous(count) => {
                    Knowledge::Anonymous(NonZeroU32::new(count).ok_or_else(|| invalid(field))?)
                }
            };
            Ok(Fact {
                owner: PlayerId(fact.owner),
                definition: CardDefId::from_index(fact.definition),
                knowledge,
            })
        })
        .collect()
}
