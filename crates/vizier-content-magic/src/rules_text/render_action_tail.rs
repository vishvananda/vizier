impl RulesTextRenderer<'_> {
fn render_regenerate(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::action_render::render_regenerate(self.catalog, face, ability)?,
    })
}

fn render_set_tapped(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::action_render::render_set_tapped(self.catalog, face, ability)?,
    })
}

fn render_destroy_all(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::action_render::render_destroy_all(self.catalog, face, ability)?,
    })
}

fn render_zone_move(
    &self,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = self
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: super::action_render::render_zone_move(self.catalog, face, ability)?,
    })
}
}

impl RulesTextRenderer<'_> {
    fn render_destroy(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        regeneration_allowed: bool,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        if ability.targets.is_empty() {
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(canonical.id),
                tokens: super::action_render::render_destroy_all(self.catalog, face, ability)?,
            });
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::action_render::render_destroy(
                self.catalog,
                face,
                ability,
                regeneration_allowed,
            )?,
        })
    }
}
