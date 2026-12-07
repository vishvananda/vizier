//! Mobilize’s printed keyword is recovered only from its complete typed contract.
use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;
impl RulesTextRenderer<'_> {
    pub(super) fn render_mobilize(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let count = crate::mobilize_count(self.catalog, ability).ok_or(
            RulesTextErrorKind::InvalidProgramShape("mobilize attack tokens and delayed sacrifice"),
        )?;
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Mobilize")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![
            RulesTextToken::Keyword(keyword, TermCase::Canonical),
            RulesTextToken::Text(format!(" {count}")),
        ];
        if self.reminder_policy == ReminderPolicy::Standard {
            let (quantity, noun, pronoun) = if count == 1 {
                ("a".to_owned(), "token", "it")
            } else {
                (
                    crate::rules_text::vocabulary::cardinal_word(count)
                        .map_or_else(|| count.to_string(), str::to_owned),
                    "tokens",
                    "them",
                )
            };
            tokens.push(RulesTextToken::Text(format!(" (Whenever this creature attacks, create {quantity} tapped and attacking 1/1 red Warrior creature {noun}. Sacrifice {pronoun} at the beginning of the next end step.)")));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
