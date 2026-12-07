use super::{
    CanonicalAbility, ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind,
    RulesTextRenderer, RulesTextToken,
};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_flanking(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if !crate::flanking::is_flanking(self.catalog, ability) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "flanking trigger graph",
            ));
        }
        let text = if self.reminder_policy == ReminderPolicy::Standard {
            format!("Flanking ({})", crate::flanking::REMINDER)
        } else {
            "Flanking".to_owned()
        };
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
