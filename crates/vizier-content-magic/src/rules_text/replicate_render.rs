use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};

impl RulesTextRenderer<'_> {
    pub(super) fn render_replicate(
        &self,
        canonical: &CanonicalAbility,
        ability: &crate::AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let Some([crate::TriggerCapture::ReplicatePayments(cost)]) =
            ability.trigger.as_ref().map(|t| t.captures.as_slice())
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "replicate casting cost and trigger",
            ));
        };
        self.validate_cast_copy(
            canonical,
            ability,
            crate::TriggerCapture::ReplicatePayments(*cost),
        )?;
        let mut tokens = match cost {
            crate::ReplicateCost::Mana(cost) => {
                let mut tokens = vec![RulesTextToken::Text("Replicate ".to_owned())];
                tokens.extend(super::super::fragments::mana_cost_tokens(
                    self.catalog,
                    *cost,
                )?);
                tokens
            }
            crate::ReplicateCost::Energy(count) => vec![RulesTextToken::Text(format!(
                "Replicate—Pay {}.",
                "{E}".repeat(usize::from(*count))
            ))],
            crate::ReplicateCost::SpellMana => vec![RulesTextToken::Text(
                "Replicate. The replicate cost is equal to its mana cost.".to_owned(),
            )],
            crate::ReplicateCost::Casualty(power) => {
                vec![RulesTextToken::Text(format!("Casualty {power}"))]
            }
        };
        if self.reminder_policy == ReminderPolicy::Standard
            && !matches!(cost, crate::ReplicateCost::Casualty(_))
        {
            tokens.push(RulesTextToken::Text(" (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
