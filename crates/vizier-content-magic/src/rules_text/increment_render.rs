use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_increment(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if !crate::is_increment_keyword(self.catalog, ability) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "increment trigger, comparison and counter",
            ));
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Increment")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever you cast a spell, if the amount of mana you spent is greater than this creature's power or toughness, put a +1/+1 counter on this creature.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
