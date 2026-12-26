use super::TokenBuilder;
use super::{
    CanonicalAbility, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer,
    RulesTextToken,
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use crate::{StaticControllerScope, StaticOperation, decode_static_operation};

#[path = "attached_toxic_render.rs"]
mod attached_toxic;

#[cfg(test)]
pub(in crate::rules_text) fn assert_attached_toxic_render_contract() {
    attached_toxic::tests::assert_toxic_grants_render_as_a_keyword_without_ability_quotes();
}

#[path = "render_resolution_granted_source.rs"]
pub(in crate::rules_text) mod granted_source;

#[path = "render_poisonous_grant.rs"]
mod poisonous_grant;

impl RulesTextRenderer<'_> {
    pub(super) fn render_registered_contract(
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
            tokens: super::super::contract_render::render_registered_contract(
                self.catalog,
                face,
                ability,
                mechanic,
                self.reminder_policy == super::super::ReminderPolicy::Standard,
            )?,
        })
    }

    pub(super) fn render_two_target_return(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        self.render_action(
            canonical,
            ability,
            super::super::two_target_return_render::render,
        )
    }

    pub(super) fn render_ninjutsu(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::ninjutsu_render::render(
                self.catalog,
                ability,
                self.reminder_policy == super::super::ReminderPolicy::Standard,
            )?,
        })
    }

    pub(super) fn render_transmute(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::transmute_render::render(
                self.catalog,
                face,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }

    pub(super) fn render_typecycling(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::typecycling_render::render(
                self.catalog,
                face,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }

    pub(super) fn render_cycling(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::cycling_render::render(
                self.catalog,
                face,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }
    pub(super) fn render_embalm(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::embalm_render::render(
                self.catalog,
                self.ability_source(ability.owner)
                    .ok_or(RulesTextErrorKind::MissingFace)?,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }
    pub(super) fn render_scavenge(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::scavenge_render::render(
                self.catalog,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }
    pub(super) fn render_unearth(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::unearth_render::render(
                self.catalog,
                ability,
                self.reminder_policy == super::ReminderPolicy::Standard,
            )?,
        })
    }
    pub(super) fn render_resolution_choice(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        if ability.activation_time_source_counter_payment().is_some() {
            Some(self.render_action(
                canonical,
                ability,
                super::super::resource_payment_render::render,
            ))
        } else if ability.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                crate::ResolutionPaymentCost::CollectEvidence { .. }
            )
        }) && ability.trigger.as_ref().is_some_and(|trigger| {
            matches!(
                trigger.event,
                crate::TriggerEventKind::StepOrPhase | crate::TriggerEventKind::AttackersDeclared
            )
        }) {
            Some(self.render_action(
                canonical,
                ability,
                super::super::collect_evidence_render::render,
            ))
        } else if ability.resolution_subgame.is_some() {
            Some(self.render_action(canonical, ability, super::super::subgame_render::render))
        } else if ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .is_some_and(crate::upkeep_opponent_control_program::matches)
        {
            Some(self.render_trigger_contract(
                canonical,
                ability,
                "trigger.upkeep_sacrifice_set_or_opponent_control",
            ))
        } else if ability.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                crate::ResolutionPaymentCost::SourceCounters { .. }
                    | crate::ResolutionPaymentCost::MoveSelectedPermanents { .. }
            ) && payment.preparation_program.is_none()
                && payment.alternate_program.is_none()
        }) {
            Some(self.render_action(
                canonical,
                ability,
                super::super::resource_payment_render::render,
            ))
        } else if ability.resolution_number_choice.is_some() {
            Some(self.render_action(
                canonical,
                ability,
                super::super::misc_render::render_counter_change,
            ))
        } else {
            None
        }
    }

    pub(super) fn render_soulbond(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let mut block = self.render_action(
            canonical,
            ability,
            crate::rules_text::render::soulbond_render::render,
        )?;
        if self.reminder_policy == super::super::ReminderPolicy::Standard {
            block.tokens.push(RulesTextToken::Text(
                " (You may pair this creature with another unpaired creature when either enters. They remain paired for as long as you control both of them.)".to_owned(),
            ));
        }
        Ok(block)
    }

    pub(super) fn render_action(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        renderer: fn(
            &DefinitionCatalog,
            AbilitySource<'_>,
            &AbilityDefinition,
        ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind>,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: renderer(self.catalog, face, ability)?,
        })
    }
}

impl RulesTextRenderer<'_> {
    pub(super) fn render_granted_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: self.render_granted_ability_tokens(ability)?,
        })
    }

    pub(in crate::rules_text) fn render_granted_body(
        &self,
        face: AbilitySource<'_>,
        selector: &crate::StaticSelectorDefinition,
        granted_definition: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        let mut granted = self.render_ability(granted_definition)?;
        let granted_type = match selector.permanent_types.as_slice() {
            [kind] => Some(Some(*kind)),
            [] if selector.object_relation == crate::StaticObjectRelation::AttachedToSource => {
                Some(None)
            }
            _ => None,
        };
        if let (Some(source_type), Some(granted_type)) = (
            super::super::fragments::object_subject_card_type(self.catalog, face),
            granted_type,
        ) {
            granted_source::replace_source_subject(
                &mut granted.tokens,
                source_type,
                granted_type,
                self.catalog.registries.subtypes.id_for("Aura"),
            );
        }
        Ok(granted.tokens)
    }

    pub(in crate::rules_text) fn render_granted_ability_tokens(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        self.render_granted_ability_tokens_for_subject(ability, None)
    }

    pub(in crate::rules_text) fn render_granted_ability_tokens_for_subject(
        &self,
        ability: &AbilityDefinition,
        subject: Option<&str>,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        self.render_granted_ability_with_options(ability, subject, None)
    }

    pub(in crate::rules_text) fn render_granted_ability_with_pump(
        &self,
        ability: &AbilityDefinition,
        pump: Option<(i64, i64)>,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        self.render_granted_ability_with_options(ability, None, pump)
    }

    pub(in crate::rules_text) fn render_granted_with_characteristics(
        &self,
        ability: &AbilityDefinition,
        power_toughness: Option<(i64, i64)>,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        self.render_granted_ability_with_options(ability, None, power_toughness)
    }

    fn render_granted_ability_with_options(
        &self,
        ability: &AbilityDefinition,
        subject: Option<&str>,
        pump: Option<(i64, i64)>,
    ) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
        if let Some(rampage) = crate::decode_rampage_keyword(self.catalog, ability) {
            return Ok(super::rampage_render::rampage_tokens(rampage.amount));
        }
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let [contribution] = ability.static_contributions.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one granted-ability contribution",
            ));
        };
        let program = self.catalog.program(contribution.program).ok_or(
            RulesTextErrorKind::InvalidProgramShape("registered granted-ability contribution"),
        )?;
        let StaticOperation::GrantAbility {
            independent: false,
            ordinal,
            only_if_no_rampage: false,
        } = decode_static_operation(program).map_err(|_| {
            RulesTextErrorKind::InvalidProgramShape("typed granted-ability contribution")
        })?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "grant-ability static operation",
            ));
        };
        let granted = self
            .catalog
            .abilities
            .iter()
            .find(|candidate| candidate.owner == face.id && candidate.ordinal == ordinal)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered granted ability ordinal",
            ))?;
        let granted_definition = granted;
        if let Some(tokens) = super::super::attached_keyword_grant_render::render(
            self.catalog,
            face,
            contribution,
            granted_definition,
            subject,
        )? {
            return Ok(tokens);
        }
        if subject.is_none()
            && pump.is_none()
            && let Some(tokens) = super::super::scavenge_render::render_source_cost_grant(
                self.catalog,
                contribution,
                granted_definition,
                self.reminder_policy() == super::super::ReminderPolicy::Standard,
            )?
        {
            return Ok(tokens);
        }
        if let Some(tokens) =
            poisonous_grant::render(self.catalog, contribution, granted_definition)?
        {
            return Ok(tokens);
        }
        if let Some(tokens) =
            super::conspire_grant_render::render(self, contribution, granted_definition)?
        {
            return Ok(tokens);
        }
        if let Some(tokens) =
            super::super::max_speed_render::render_grant(self, contribution, granted_definition)?
        {
            return Ok(tokens);
        }
        if granted_definition
            .programs
            .replacement
            .and_then(|id| self.catalog.program(id))
            .and_then(crate::riot::decode)
            == Some(StaticOperation::Riot)
        {
            if contribution.condition.is_some() || subject.is_some() || pump.is_some() {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "riot grant selector",
                ));
            }
            let (prefix, singular) = super::super::static_render::static_subject(
                self.catalog,
                Some(&contribution.selector),
                true,
            )?;
            let mut output = TokenBuilder::default();
            output.extend(prefix);
            output.text(if singular {
                " has riot."
            } else {
                " have riot."
            });
            return Ok(output.finish());
        }
        if super::super::artifact_animation_render::mechanic_name(self.catalog, granted_definition)
            == Some("keyword.fabricate")
        {
            if contribution.condition.is_some() || subject.is_some() || pump.is_some() {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "fabricate grant selector",
                ));
            }
            let (prefix, singular) = super::super::static_render::static_subject(
                self.catalog,
                Some(&contribution.selector),
                true,
            )?;
            let mut keyword =
                super::super::fabricate_render::render(self.catalog, face, granted_definition)?;
            let Some(RulesTextToken::Text(first)) = keyword.first_mut() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "fabricate grant keyword",
                ));
            };
            if first != "Fabricate " {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "fabricate grant keyword",
                ));
            }
            "fabricate ".clone_into(first);
            let mut output = TokenBuilder::default();
            output.extend(prefix);
            output.text(if singular { " has " } else { " have " });
            output.extend(keyword);
            output.text(".");
            return Ok(output.finish());
        }
        if let Some(tokens) = super::subtype_grant_render::render_frenzy_grant(
            self,
            self.catalog,
            &contribution.selector,
            granted_definition,
        )? {
            return Ok(tokens);
        }
        if let Some(tokens) = super::super::outlast_render::grant(
            self.catalog,
            &contribution.selector,
            granted_definition,
        )? {
            return Ok(tokens);
        }
        if crate::melee::is_keyword(self.catalog, granted_definition) {
            let mut output = TokenBuilder::default();
            output.extend(
                super::super::static_render::static_subject(
                    self.catalog,
                    Some(&contribution.selector),
                    true,
                )?
                .0,
            );
            output.text(" have melee.");
            if self.reminder_policy() == super::super::ReminderPolicy::Standard {
                output.text(
                    " (If a creature has multiple instances of melee, each triggers separately.)",
                );
            }
            return Ok(output.finish());
        }
        let granted_tokens =
            self.render_granted_body(face, &contribution.selector, granted_definition)?;
        if let Some(tokens) = attached_toxic::render(
            self.catalog,
            &contribution.selector,
            granted_definition,
            subject,
        )? {
            return Ok(tokens);
        }
        let mut output = TokenBuilder::default();
        if let Some(subject) = subject {
            output.text(subject);
        } else if let Some(subject) =
            granted_source::conditional_attached_subject(self.catalog, &contribution.selector)?
        {
            output.extend(subject);
        } else if contribution.selector.controller == StaticControllerScope::Any
            && contribution.selector.object_relation == crate::StaticObjectRelation::Any
        {
            let capitalized = contribution.selector.color.is_some();
            if !capitalized {
                output.text("All ");
            }
            output.extend(
                super::super::static_render::static_subject(
                    self.catalog,
                    Some(&contribution.selector),
                    capitalized,
                )?
                .0,
            );
        } else {
            output.extend(
                super::super::static_render::static_subject(
                    self.catalog,
                    Some(&contribution.selector),
                    true,
                )?
                .0,
            );
        }
        let relation = contribution.selector.object_relation;
        if let Some((power, toughness)) = pump {
            output.text(format!(" gets {power:+}/{toughness:+} and"));
        }
        output.text(
            if matches!(
                relation,
                crate::StaticObjectRelation::AttachedToSource
                    | crate::StaticObjectRelation::PairedWithSource
                    | crate::StaticObjectRelation::ChosenObject
            ) {
                " has \""
            } else {
                " have \""
            },
        );
        output.extend(granted_tokens);
        if self.mechanic_name(granted_definition) == Some("upkeep.cumulative_payment") {
            output.text(".");
        }
        output.text("\"");
        output.extend(super::named_token_render::reminder(
            self.catalog,
            face,
            granted_definition,
        )?);
        Ok(output.finish())
    }
}
