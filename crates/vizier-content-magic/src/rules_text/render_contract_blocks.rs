use super::{
    AbilityDefinition, AbilityKind, CanonicalAbility, RulesTextBlock, RulesTextBlockSource,
    RulesTextErrorKind, RulesTextRenderer,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_trigger_contract(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::trigger_contract_render::render_trigger_contract(
                self.catalog,
                face,
                ability,
                mechanic,
            )?,
        })
    }

    pub(super) fn render_complex(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: if mechanic.starts_with("station.") {
                super::super::station_striation_render::render(self, self.catalog, &[ability])?
            } else {
                super::super::complex_render::render_complex(
                    self.catalog,
                    face,
                    ability,
                    mechanic,
                    self.reminder_policy == super::super::ReminderPolicy::Standard,
                )?
            },
        })
    }

    pub(super) fn render_ordered(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::ordered_render::render_ordered(self.catalog, face, ability)?,
        })
    }

    pub(super) fn render_static(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if canonical.kind != AbilityKind::Static {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "static public ability",
            ));
        }
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::static_render::render_static_operation(
                self,
                self.catalog,
                face,
                ability,
            )?,
        })
    }
}
