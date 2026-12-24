//! Typed composition of abilities originating in one source clause.
use super::{
    AbilityDefId, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer,
    RulesTextToken, compound_protection, object_subject,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_ability_group(
        &self,
        ability_ids: &[AbilityDefId],
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        // Abilities of one printed clause that carry the clause's source
        // text as their display are one block of that text, such as a
        // static ability that grants an ability beside its other changes.
        // Independent occurrences of one trigger on a keyword line
        // still count separately (rule 113.2c). A single trigger with
        // several different events shares one printed display.
        if let Some(first) = ability_ids.first().and_then(|id| self.catalog.ability(*id))
            && let Some(display) = first.display.as_deref()
            && !(first.trigger.is_some()
                && ability_ids.len() > 1
                && ability_ids.iter().all(|id| {
                    self.catalog.ability(*id).is_some_and(|ability| {
                        ability.mechanic == first.mechanic && ability.trigger == first.trigger
                    })
                }))
            && ability_ids.iter().all(|id| {
                self.catalog
                    .ability(*id)
                    .is_some_and(|ability| ability.display.as_deref() == Some(display))
            })
        {
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
                tokens: display.tokens.clone(),
            });
        }
        if let Some(block) = super::super::decayed_render::render_group(
            self.catalog,
            ability_ids,
            self.reminder_policy == super::super::ReminderPolicy::Standard,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::super::attached_keyword_pump_grant_render::render(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        if let Some(block) =
            super::super::attached_grant_group_render::render(self, self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::attached_granted_ability_group_render::render(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        if let Some(block) =
            super::super::attached_activated_grant_render::render(self, self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::conditional_attached_keyword_group_render::render_group(
            self.catalog,
            ability_ids,
        ) {
            return Ok(block);
        }
        if let Some(first) = ability_ids.first().and_then(|id| self.catalog.ability(*id))
            && let Some(face) = self.ability_source(first.owner)
            && let Some(tokens) =
                super::super::haunt_render::group(self.catalog, face, ability_ids)?
        {
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(first.id),
                tokens,
            });
        }
        if let Some(block) = super::super::champion_render::render_group(
            self.catalog,
            ability_ids,
            self.reminder_policy == super::super::ReminderPolicy::Standard,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::super::ravenous_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::trigger_contract_render::render_attached_counter_group(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::super::graft_render::render_group(self.catalog, ability_ids)? {
            return Ok(block);
        }
        if let Some(block) = super::super::fading_render::render_group(self.catalog, ability_ids)? {
            return Ok(block);
        }
        if let Some(block) = super::super::reconfigure_render::render_group(
            self.catalog,
            ability_ids,
            self.reminder_policy == super::super::ReminderPolicy::Standard,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::super::sunburst_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::modular_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::vanishing_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::impending_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::station_striation_render::render_group(self, self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::cascade_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = self.render_attached_granted_group(ability_ids)? {
            return Ok(block);
        }
        if let Some(block) =
            super::super::attached_named_activated_render::render(self, self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::attached_aura_characteristics_render::render_group(
            self.catalog,
            ability_ids,
        ) {
            return Ok(block);
        }
        if let Some(block) =
            super::super::attached_characteristics_render::render_group(self.catalog, ability_ids)
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::food_render::render_entry_or_death_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::misc_render::render_entry_or_death_group(self, self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = super::super::typed_action_render::render_hand_shuffle_entry_or_death(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::prowess_group_render::render_group(self, ability_ids)? {
            return Ok(block);
        }
        if let Some(block) = compound_protection::render_group(self, ability_ids)? {
            return Ok(block);
        }
        if let Some(block) =
            super::super::artifact_animation_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) =
            super::super::linked_exile_payment_render::render_group(self.catalog, ability_ids)?
        {
            return Ok(block);
        }
        if let Some(block) = self.render_untap_group(ability_ids)? {
            return Ok(block);
        }
        if let Some(block) = super::super::attached_granted_characteristic_group_render::render(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        if let Some(block) = super::super::attached_characteristic_group_render::render(
            self,
            self.catalog,
            ability_ids,
        )? {
            return Ok(block);
        }
        self.render_flat_group(ability_ids)
    }

    fn render_untap_group(
        &self,
        ability_ids: &[AbilityDefId],
    ) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
        if let [entry, untap] = ability_ids
            && let (Some(entry), Some(untap)) =
                (self.catalog.ability(*entry), self.catalog.ability(*untap))
            && entry.owner == untap.owner
            && self.mechanic_name(entry) == Some("replacement.enters_tapped")
            && self.mechanic_name(untap) == Some("turn.untap_restriction")
        {
            self.render_ability(entry)?;
            self.render_ability(untap)?;
            let face = self
                .ability_source(entry.owner)
                .ok_or(RulesTextErrorKind::MissingFace)?;
            let mut tokens = object_subject(self.catalog, face, true);
            tokens.push(RulesTextToken::Text(
                " enters tapped and doesn't untap during your untap step.".to_owned(),
            ));
            return Ok(Some(RulesTextBlock {
                source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
                tokens,
            }));
        }
        if let [power_toughness, untap] = ability_ids
            && self
                .catalog
                .ability(*power_toughness)
                .is_some_and(|ability| {
                    self.mechanic_name(ability) == Some("continuous.dance_attached_characteristics")
                })
            && self.catalog.ability(*untap).is_some_and(|ability| {
                self.mechanic_name(ability) == Some("turn.dance_untap_restriction")
            })
        {
            self.render_ability(
                self.catalog
                    .ability(*power_toughness)
                    .ok_or(RulesTextErrorKind::MissingAbility)?,
            )?;
            self.render_ability(
                self.catalog
                    .ability(*untap)
                    .ok_or(RulesTextErrorKind::MissingAbility)?,
            )?;
            return Ok(Some(RulesTextBlock {
                source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
                tokens: vec![RulesTextToken::Text(
                    "Enchanted creature gets +1/+1 and doesn't untap during its controller's untap step."
                        .to_owned(),
                )],
            }));
        }
        Ok(None)
    }

    fn render_flat_group(
        &self,
        ability_ids: &[AbilityDefId],
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let separator = if ability_ids.iter().all(|id| {
            self.catalog.ability(*id).is_some_and(|ability| {
                matches!(
                    self.mechanic_name(ability),
                    Some(
                        "keyword.afterlife"
                            | "keyword.myriad"
                            | "keyword.enlist"
                            | "keyword.soulshift"
                            | "keyword.fabricate"
                            | "keyword.fabricate.reminder"
                    )
                )
            })
        }) {
            ", "
        } else {
            " "
        };
        let mut tokens = Vec::new();
        for (index, ability_id) in ability_ids.iter().enumerate() {
            let ability = self
                .catalog
                .ability(*ability_id)
                .ok_or(RulesTextErrorKind::MissingAbility)?;
            let mut block = self.render_ability(ability)?;
            if index != 0
                && crate::is_myriad_keyword(self.catalog, ability)
                && let Some(RulesTextToken::Keyword(_, case)) = block.tokens.first_mut()
            {
                *case = super::super::token::TermCase::Lowercase;
            }
            if index != 0 {
                tokens.push(RulesTextToken::Text(separator.to_owned()));
            }
            tokens.extend(block.tokens);
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
            tokens,
        })
    }
}
