use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_melee(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("melee trigger and pump");
        if !crate::melee::is_keyword(self.catalog, ability) {
            return Err(invalid());
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Melee")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever this creature attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
