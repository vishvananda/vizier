impl RulesTextRenderer<'_> {
    fn render_source_life_change(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.render_action(
            canonical,
            ability,
            super::trigger_render::render_source_life_change_trigger,
        )
    }

    fn render_numeric_damage(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::numeric_render::render_damage(self.catalog, face, ability)?,
    })
}

fn render_draw(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
    targeted: bool,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let mut output = TokenBuilder::default();
    super::fragments::append_spell_additional_costs(self.catalog, &mut output, ability)?;
    output.extend(super::numeric_render::render_draw(self.catalog, face, ability, targeted)?);
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: output.finish(),
    })
}

fn render_life_gain(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
    targeted: bool,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::numeric_render::render_life_gain(self.catalog, face, ability, targeted)?,
    })
}

fn render_optional_payment_trigger(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    if canonical.kind != AbilityKind::Triggered {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "triggered optional-payment ability",
        ));
    }
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::trigger_render::render_optional_payment_trigger(
            self.catalog,
            face,
            ability,
        )?,
    })
}
}
