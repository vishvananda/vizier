//! Global cast and land-play restrictions keyed by immutable name provenance.

use vizier_content_magic::{CardDefId, ExpansionCode, StaticRestriction};

use super::{EngineFault, MagicEngine};

impl MagicEngine {
    pub(super) fn original_expansion_action_allowed(
        &self,
        definition: CardDefId,
    ) -> Result<bool, EngineFault> {
        if !crate::state::verifying_memos()
            && (!self.pack.prohibits_expansions()
                || self.rules_query().has_static_free_battlefield())
        {
            return Ok(true);
        }
        let prohibited = self.prohibited_original_expansions()?;
        self.original_expansion_action_allowed_with(definition, &prohibited)
    }

    pub(super) fn prohibited_original_expansions(&self) -> Result<Vec<ExpansionCode>, EngineFault> {
        if !self.pack.prohibits_expansions()
            || (!crate::state::verifying_memos()
                && self.rules_query().has_static_free_battlefield())
        {
            return Ok(Vec::new());
        }
        let mut prohibited = self
            .live_static_restrictions()?
            .iter()
            .filter_map(|live| match live.restriction {
                StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { expansion } => {
                    Some(expansion)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        prohibited.sort_unstable();
        prohibited.dedup();
        Ok(prohibited)
    }

    pub(super) fn original_expansion_action_allowed_with(
        &self,
        definition: CardDefId,
        prohibited: &[ExpansionCode],
    ) -> Result<bool, EngineFault> {
        let card = self
            .pack
            .get(definition)
            .ok_or(EngineFault::SpellDefinition)?;
        Ok(!card
            .original_set_codes
            .iter()
            .any(|expansion| prohibited.binary_search(expansion).is_ok()))
    }
}
