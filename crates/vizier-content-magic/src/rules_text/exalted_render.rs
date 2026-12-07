use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_exalted(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("exalted trigger and pump");
        if !crate::is_exalted_keyword(self.catalog, ability) {
            return Err(invalid());
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Exalted")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
