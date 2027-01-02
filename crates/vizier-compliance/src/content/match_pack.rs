//! The pack that a real match of a case's cards loads.
//!
//! The whole pack turns on every mechanic switch of the engine, so a case on
//! it cannot show a switch that a match with few cards leaves off.

use std::collections::BTreeSet;
use std::path::Path;

use vizier_content_magic::LoadedCardPack;
use vizier_content_magic::content_parts::{load_pack, select_pack_cards};
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::pack_error;
use crate::ComplianceError;

/// The mana sources that elaboration may place in an isolated action.
const BASIC_LANDS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

pub(crate) struct MatchPackCompiler {
    whole: LoadedCardPack,
    recent: Option<(BTreeSet<String>, CardPack)>,
}

impl MatchPackCompiler {
    pub(crate) fn new(path: &Path) -> Result<Self, ComplianceError> {
        Ok(Self {
            whole: load_pack(path).map_err(|error| pack_error(&error))?,
            recent: None,
        })
    }

    /// The pack of the cards that the case names. A card name that only an
    /// answer states needs no row: every match pack holds all card names.
    pub(crate) fn compile(
        &mut self,
        input: &proto::ComplianceInput,
    ) -> Result<CardPack, ComplianceError> {
        if !input.definitions.is_empty() {
            return Err(ComplianceError::unsupported(
                "match pack: a case with local card definitions is not run",
            ));
        }
        let mut references = crate::adapter::candidate_names(input);
        // Elaboration may place a basic land while it fills the defaults of
        // an isolated action.
        if input
            .header
            .as_ref()
            .is_some_and(|header| header.default_profile == crate::DEFAULT_PROFILE)
        {
            references.extend(BASIC_LANDS.map(str::to_owned));
        }
        let cards = references
            .iter()
            .map(|reference| self.oracle_id(reference))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if let Some((recent, pack)) = &self.recent
            && *recent == cards
        {
            return Ok(pack.clone());
        }
        let ids = cards.iter().map(String::as_str).collect::<Vec<_>>();
        let content = select_pack_cards(&self.whole, &ids).map_err(|error| pack_error(&error))?;
        let pack = CardPack::from_parts(content).map_err(|error| pack_error(&error))?;
        self.recent = Some((cards, pack.clone()));
        Ok(pack)
    }

    fn oracle_id(&self, reference: &str) -> Result<String, ComplianceError> {
        let catalog = &self.whole.catalog;
        let id = match reference.strip_prefix("oracle:") {
            Some(oracle) => catalog.id_for_oracle(oracle),
            None => catalog.id_for_name(reference),
        };
        id.and_then(|id| catalog.card(id))
            .map(|card| card.oracle_id.clone())
            .ok_or_else(|| {
                ComplianceError::unsupported(format!(
                    "match pack: the pack has no card {reference}"
                ))
            })
    }
}
