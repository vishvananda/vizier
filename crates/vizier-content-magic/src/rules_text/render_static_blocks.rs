impl RulesTextRenderer<'_> {
    fn render_static_restriction(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::static_render::render_static_restriction(
                self.catalog,
                face,
                ability,
                self.reminder_policy == ReminderPolicy::Standard,
            )?,
        })
    }

    fn render_static_auxiliary(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::static_render::render_static_auxiliary(self.catalog, ability)?,
        })
    }
}
