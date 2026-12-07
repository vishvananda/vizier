use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};

impl RulesTextRenderer<'_> {
    pub(super) fn render_conspire(
        &self,
        canonical: &CanonicalAbility,
        ability: &crate::AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.validate_cast_copy(canonical, ability, crate::TriggerCapture::ConspirePaid)?;
        let mut text = "Conspire".to_owned();
        if self.reminder_policy == ReminderPolicy::Standard {
            text.push_str(" (As you cast this spell, you may tap two untapped creatures you control that share a color with it. When you do, copy it and you may choose new targets for the copy.)");
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: vec![RulesTextToken::Text(text)],
        })
    }
}
