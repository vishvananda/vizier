use std::collections::BTreeMap;

use vizier_core::Hash256;

use crate::{AbilityDefId, CardNameId, KeywordAbilityId};

use super::{CurrentRulesTextReport, ReminderPolicy, RulesTextRenderer, RulesTextSubstitution};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CurrentRulesTextKey {
    cardpack: Hash256,
    name: CardNameId,
    abilities: Vec<AbilityDefId>,
    keywords: Vec<KeywordAbilityId>,
    substitutions: Vec<RulesTextSubstitution>,
    reminder_policy: ReminderPolicy,
}

/// Pure memoization for source-blind current-object formatting.
#[derive(Debug, Clone, Default)]
pub struct RulesTextCache {
    current: BTreeMap<CurrentRulesTextKey, CurrentRulesTextReport>,
}

impl RulesTextCache {
    #[must_use]
    pub fn render_current(
        &mut self,
        cardpack: Hash256,
        renderer: &RulesTextRenderer<'_>,
        name: CardNameId,
        abilities: &[AbilityDefId],
        keywords: &[KeywordAbilityId],
        substitutions: &[RulesTextSubstitution],
    ) -> CurrentRulesTextReport {
        let key = CurrentRulesTextKey {
            cardpack,
            name,
            abilities: abilities.to_vec(),
            keywords: keywords.to_vec(),
            substitutions: substitutions.to_vec(),
            reminder_policy: renderer.reminder_policy(),
        };
        self.current
            .entry(key)
            .or_insert_with(|| renderer.render_current(name, abilities, keywords, substitutions))
            .clone()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.current.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.current.is_empty()
    }
}
