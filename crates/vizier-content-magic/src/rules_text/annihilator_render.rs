use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;
use std::fmt::Write;

impl RulesTextRenderer<'_> {
    pub(super) fn render_annihilator(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let amount = crate::annihilator_amount(self.catalog, ability).ok_or(
            RulesTextErrorKind::InvalidProgramShape("annihilator attack sacrifice"),
        )?;
        let mut text = format!("Annihilator {amount}");
        if self.reminder_policy == ReminderPolicy::Standard {
            let objects = if amount == 1 {
                "a permanent".to_owned()
            } else {
                format!(
                    "{} permanents",
                    super::super::vocabulary::cardinal_word(i64::from(amount))
                        .map_or_else(|| amount.to_string(), str::to_owned)
                )
            };
            write!(text, " (Whenever this creature attacks, defending player sacrifices {objects} of their choice.)").expect("writing to a string");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
