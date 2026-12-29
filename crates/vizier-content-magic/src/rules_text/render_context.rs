use super::{
    AbilitySource, OracleTextSidecar, ReminderPolicy, RulesTextErrorKind, RulesTextRenderer,
};
use super::{RulesTextBlock, RulesTextToken};
use crate::{AbilityDefinition, AbilityOwner, DefinitionCatalog};

const MAX_RENDERED_ABILITIES: usize = 1_024;
const MAX_TOKEN_DEPTH: u8 = 16;

impl<'a> RulesTextRenderer<'a> {
    /// Supplies the release-keyed sidecar required by `ReminderPolicy::Source`.
    #[must_use]
    pub const fn with_source(mut self, source: &'a OracleTextSidecar) -> Self {
        self.source = Some(source);
        self
    }

    #[must_use]
    pub const fn reminder_policy(&self) -> ReminderPolicy {
        self.reminder_policy
    }

    pub(in crate::rules_text) fn render_ability(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if let Some(display) = &ability.display {
            return Ok(RulesTextBlock {
                source: crate::RulesTextBlockSource::Ability(ability.id),
                tokens: display.tokens.clone(),
            });
        }
        let mut block = self.render_ability_body(ability)?;
        if ability
            .traits
            .contains(&crate::AbilityTrait::TriggerOnceEachTurn)
        {
            block.tokens.push(RulesTextToken::Text(
                " This ability triggers only once each turn.".to_owned(),
            ));
            if self.mechanic_name(ability) == Some("object.investigate")
                && ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == crate::TriggerSubject::Any
                        && trigger
                            .event
                            .observes_battlefield_death(trigger.from_zone, trigger.to_zone)
                })
            {
                let mut reminder = crate::rules_text::fragments::TokenBuilder::default();
                crate::rules_text::investigate_render::append_reminder(&mut reminder);
                block.tokens.extend(reminder.finish());
            }
        }
        if self.reminder_policy == ReminderPolicy::Standard
            && self.mechanic_name(ability) == Some("copy.observed_spell.reminder")
        {
            block.tokens.push(RulesTextToken::Text(
                " (A copy of a permanent spell becomes a token.)".to_owned(),
            ));
        }
        if self.reminder_policy == ReminderPolicy::Standard
            && crate::rules_text::decayed_render::token_reminder(self.catalog, ability)
        {
            block.tokens.push(RulesTextToken::Text(
                " (A creature with decayed can't block. When it attacks, sacrifice it at end of combat.)".to_owned(),
            ));
        }
        Ok(block)
    }

    fn render_ability_body(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        // A program without an attributed display can still be rendered from
        // its typed operands, independently of any card or mechanic name.
        if ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .and_then(crate::attached_combat_power_damage_program::decode_source_combat_prevention)
            .is_some()
        {
            self.charge_ability()?;
            let face = self
                .ability_source(ability.owner)
                .ok_or(RulesTextErrorKind::InvalidProgramShape("ability source"))?;
            return Ok(RulesTextBlock {
                source: super::RulesTextBlockSource::Ability(ability.id),
                tokens: super::super::unblocked_optional_damage_render::render(
                    self.catalog,
                    face,
                    ability,
                )?,
            });
        }
        // The ability of a card that gained suspend (rule 702.62a).
        if self.mechanic_name(ability) == Some("internal.gained_suspend") {
            return Ok(RulesTextBlock {
                source: crate::RulesTextBlockSource::Ability(ability.id),
                tokens: vec![RulesTextToken::Text(
                    "At the beginning of your upkeep, if this card is suspended, remove a time \
                     counter from it."
                        .to_owned(),
                )],
            });
        }
        if matches!(
            self.mechanic_name(ability),
            Some("keyword.decayed" | "trigger.source_combat_schedule_sacrifice")
        ) {
            return crate::rules_text::decayed_render::render_sacrifice_schedule(
                self.catalog,
                ability,
            );
        }
        if let Some(block) = super::super::forecast_render::render(self, ability)
            .or_else(|| super::super::delayed_damage_render::render(self.catalog, ability))
            .or_else(|| self.render_cipher(ability))
        {
            return block;
        }
        let learn_primary = ability.programs.resolution.and_then(|id| {
            self.catalog
                .program(id)
                .and_then(crate::decode_learn_suffix)
                .map(|p| (id, p))
        });
        if let Some((program_id, primary_program)) = learn_primary {
            let program =
                self.catalog
                    .program(program_id)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "registered Learn resolution",
                    ))?;
            let player = match program.operations.get(primary_program.operations.len()) {
                Some(vizier_rules::Operation::Choose { player, .. }) => *player,
                _ => return Err(RulesTextErrorKind::InvalidProgramShape("Learn controller")),
            };
            let mut targets = ability
                .targets
                .iter()
                .flat_map(|target| {
                    std::iter::repeat_n(&target.predicate, usize::from(target.maximum))
                })
                .peekable();
            for parameter in &program.parameters {
                let player_target = matches!(
                    targets.peek(),
                    Some(
                        crate::TargetPredicate::Any
                            | crate::TargetPredicate::Player
                            | crate::TargetPredicate::PlayerOrPlaneswalker
                            | crate::TargetPredicate::PlayerAttackedThisTurn
                            | crate::TargetPredicate::PlayerHolding { .. }
                            | crate::TargetPredicate::OpponentPlayer
                            | crate::TargetPredicate::OpponentPlayerOrPlaneswalker
                    )
                );
                if *parameter == player {
                    if player_target {
                        return Err(RulesTextErrorKind::InvalidProgramShape("Learn controller"));
                    }
                    break;
                }
                if parameter.value_type == vizier_rules::ValueType::Target
                    || (parameter.value_type == vizier_rules::ValueType::Player && player_target)
                {
                    targets.next();
                }
            }
            let mut catalog = self.catalog.clone();
            let index = usize::try_from(program_id.index()).map_err(|_| {
                RulesTextErrorKind::InvalidProgramShape("registered Learn resolution")
            })?;
            let slot =
                catalog
                    .programs
                    .get_mut(index)
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "registered Learn resolution",
                    ))?;
            *slot = primary_program;
            let alternate = RulesTextRenderer {
                catalog: &catalog,
                reminder_policy: self.reminder_policy,
                source: self.source,
                render_budget: std::cell::Cell::new(self.render_budget.get()),
                shared_budget: self.shared_budget,
                token_depth: self.token_depth,
                cantrip_catalog: std::cell::RefCell::new(None),
            };
            let mut block = alternate.render_ability_body(ability)?;
            self.render_budget.set(alternate.render_budget.get());
            block
                .tokens
                .push(super::RulesTextToken::Text("\nLearn.".to_owned()));
            return Ok(block);
        }
        if self.mechanic_name(ability) == Some("case.solve") {
            self.charge_ability()?;
            return super::super::case_render::block(self.catalog, ability);
        }
        if self.mechanic_name(ability) == Some("casting.suspend") {
            self.charge_ability()?;
            return super::super::suspend_render::ability_block(self.catalog, ability);
        }
        if self.mechanic_name(ability) == Some("layout.saga_read_ahead") {
            return super::super::saga_render::read_ahead(self.catalog, ability);
        }
        if let Some(trigger) = &ability.trigger
            && matches!(trigger.event, crate::TriggerEventKind::SagaChapter(_))
            && self.mechanic_name(ability) != Some("saga.chapter")
        {
            let mut body = ability.clone();
            body.kind = crate::AbilityKind::Spell;
            body.trigger = None;
            let mut block = self.render_ability(&body)?;
            let symbols = std::iter::once(trigger.event)
                .chain(trigger.additional_events.iter().copied())
                .filter_map(|event| match event {
                    crate::TriggerEventKind::SagaChapter(chapter) => {
                        Some(super::super::saga_render::roman(chapter))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(", ");
            block
                .tokens
                .insert(0, super::RulesTextToken::Text(format!("{symbols} — ")));
            return Ok(block);
        }
        if let Some(tokens) = super::super::leveler_render::render(self.catalog, ability)?
            .or(super::super::outlast_render::render(self.catalog, ability)?)
        {
            return Ok(RulesTextBlock {
                source: super::RulesTextBlockSource::Ability(ability.id),
                tokens,
            });
        }
        if let Some(block) = super::gift::ability(self, ability)? {
            return Ok(block);
        }
        if let crate::AbilityOwner::Face(owner) = ability.owner
            && self
                .catalog
                .face(owner)
                .is_some_and(|face| face.bestow_cost.is_some())
            && ability.traits.contains(&crate::AbilityTrait::AuraSpell)
        {
            return crate::rules_text::bestow_render::block(self.catalog, owner);
        }
        if ability
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.awaken.is_some())
        {
            return super::super::awaken_render::block(self, self.catalog, ability);
        }
        if ability
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.cleave.is_some())
        {
            return super::super::cleave_render::block(self, self.catalog, ability);
        }
        if ability
            .mode_choice
            .as_ref()
            .is_some_and(|choice| choice.overload.is_some())
        {
            return super::super::overload_render::block(self, self.catalog, ability);
        }
        let mut block = if ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.observation_condition == Some(crate::TriggerObservationCondition::SourceSaddled)
        }) {
            let mut ordinary = ability.clone();
            ordinary
                .trigger
                .as_mut()
                .expect("checked trigger")
                .observation_condition = None;
            let mut block = self.render_ability_effects(&ordinary)?;
            super::super::saddle_render::annotate(&mut block.tokens)?;
            block
        } else {
            self.render_ability_effects(ability)?
        };
        self.prefix_activation_words(ability, &mut block.tokens);
        if let Some(maximum) = ability.variable_maximum {
            block.tokens.insert(
                0,
                RulesTextToken::Text(format!("{}\n", crate::variable_maximum_text(maximum))),
            );
        }
        super::super::blight_render::append_reminder(
            &mut block.tokens,
            &ability.additional_costs,
            self.reminder_policy == ReminderPolicy::Standard,
        );
        if ability.traits.contains(&crate::AbilityTrait::Solved) {
            block
                .tokens
                .insert(0, RulesTextToken::Text("Solved — ".to_owned()));
        }
        Ok(block)
    }

    /// Hellbent, Renew, Channel-style, Formidable and Coven ability words, in that order.
    fn prefix_activation_words(
        &self,
        ability: &AbilityDefinition,
        tokens: &mut Vec<RulesTextToken>,
    ) {
        if let Some((word, _)) =
            super::super::artifact_animation_render::mechanic_name(self.catalog, ability)
                .and_then(super::super::activation_count_render::presentation)
        {
            tokens.insert(0, RulesTextToken::Text(word.to_owned()));
        }
        if super::super::hellbent_render::has_activation_word(self.catalog, ability)
            && ability.activation.as_ref().is_some_and(|activation| {
                activation.conditions.iter().any(|condition| {
                    condition.value == crate::ActivationConditionValue::ActivatorHandSize
                        && condition.comparison == vizier_rules::IntegerComparison::Equal
                        && condition.operand == 0
                })
            })
        {
            tokens.insert(0, RulesTextToken::Text("Hellbent — ".to_owned()));
        }
        if super::super::cohort_render::is_cohort(self.catalog, ability) {
            tokens.insert(0, RulesTextToken::Text("Cohort — ".to_owned()));
        }
        if super::super::renew_render::is_renew(self.catalog, ability) {
            tokens.insert(0, RulesTextToken::Text("Renew — ".to_owned()));
        }
        if let Some(word) = super::super::channel_render::hand_discard_word(self.catalog, ability) {
            tokens.insert(0, RulesTextToken::Text(word.to_owned()));
        }
        if super::super::activation_total_power::has_formidable_word(self.catalog, ability) {
            tokens.insert(0, RulesTextToken::Text("Formidable — ".to_owned()));
        }
        if super::super::activation_distinct_power::has_coven_word(self.catalog, ability) {
            tokens.insert(0, RulesTextToken::Text("Coven — ".to_owned()));
        }
    }

    pub(super) fn begin_render(&self) {
        if self.shared_budget.is_none() {
            self.render_budget.set(MAX_RENDERED_ABILITIES);
        }
    }

    pub(super) fn charge_ability(&self) -> Result<(), RulesTextErrorKind> {
        let budget = self.shared_budget.unwrap_or(&self.render_budget);
        let remaining =
            budget
                .get()
                .checked_sub(1)
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "bounded rules-text expansion",
                ))?;
        budget.set(remaining);
        Ok(())
    }

    pub(crate) fn ability_source(&self, owner: AbilityOwner) -> Option<AbilitySource<'_>> {
        let mut source = AbilitySource::new(self.catalog, owner)?;
        source.render_budget = Some(self.shared_budget.unwrap_or(&self.render_budget));
        source.token_depth = self.token_depth;
        Some(source)
    }

    pub(super) fn is_embedded_companion(
        &self,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> bool {
        // A card that gives suspend defines the upkeep ability of the card
        // that gains it, and does not have the ability itself.
        if self.mechanic_name(ability) == Some("internal.gained_suspend") {
            return true;
        }
        if self.mechanic_name(ability) != Some("copy.upkeep_recopy_with_exceptions") {
            return false;
        }
        face.abilities.iter().copied().any(|candidate| {
            self.catalog.ability(candidate).is_some_and(|definition| {
                definition.static_contributions.iter().any(|contribution| {
                    self.catalog
                        .program(contribution.program)
                        .is_some_and(|program| {
                            matches!(
                                crate::decode_static_operation(program),
                                Ok(crate::StaticOperation::EntersAsCopy {
                                    retain_companion_ability: true,
                                    ..
                                })
                            )
                        })
                })
            })
        })
    }

    pub(in crate::rules_text) fn for_embedded_token(
        catalog: &'a DefinitionCatalog,
        source: AbilitySource<'a>,
    ) -> Result<Self, RulesTextErrorKind> {
        if source.token_depth >= MAX_TOKEN_DEPTH {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "bounded token nesting",
            ));
        }
        let budget = source
            .render_budget
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "shared rules-text expansion budget",
            ))?;
        let mut renderer = Self::new(catalog, ReminderPolicy::None);
        renderer.shared_budget = Some(budget);
        renderer.token_depth = source.token_depth + 1;
        Ok(renderer)
    }
}
