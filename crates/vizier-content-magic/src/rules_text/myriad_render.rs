use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::AbilityDefinition;

impl RulesTextRenderer<'_> {
    pub(super) fn render_myriad(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if !crate::is_myriad_keyword(self.catalog, ability) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "myriad attack copy and delayed exile",
            ));
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Myriad")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever this creature attacks, for each opponent other than defending player, you may create a token copy that's tapped and attacking that player or a planeswalker they control. Exile the tokens at end of combat.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}
