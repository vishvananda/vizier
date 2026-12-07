//! Qualified hexproof shares the ordinary hexproof targeting boundary.
use super::RulesQuery;
use crate::state::ObjectReference;
use vizier_content_magic::{ColorSet, HexproofFromQuality, KeywordAbilityId};

impl RulesQuery<'_> {
    pub(in crate::game) fn qualified_hexproof_prevents_targeting(
        &self,
        current: &[KeywordAbilityId],
        source: &ObjectReference,
        source_colors: Option<ColorSet>,
    ) -> bool {
        let keywords = &self.pack.catalog().registries.keywords;
        let mut qualities = HexproofFromQuality::ALL
            .into_iter()
            .filter(|quality| {
                keywords
                    .id_for(quality.oracle_name())
                    .is_some_and(|id| current.contains(&id))
            })
            .peekable();
        if qualities.peek().is_none() {
            return false;
        }
        source_colors
            .map_or_else(
                || {
                    crate::game::protection::reference_colors(
                        self.state,
                        self.pack,
                        self.characteristic_rules,
                        source,
                    )
                },
                Ok,
            )
            .map_or(true, |colors| {
                qualities.into_iter().any(|quality| quality.matches(colors))
            })
    }
}
