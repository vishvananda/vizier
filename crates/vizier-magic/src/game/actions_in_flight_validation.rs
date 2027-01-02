#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::resolution_object_choice::current_object_choice;
#[allow(
    clippy::wildcard_imports,
    reason = "the validation shard shares the action module's private engine vocabulary"
)]
use super::*;
use crate::game::in_flight::InFlightStage as Stage;
use crate::game::random_discard::RandomDiscardWitnessExt as _;
#[path = "actions_in_flight_division.rs"]
mod division;
#[cfg(test)]
pub(in crate::game) use division::assert_division_regressions;
use division::validate_target_division;
use vizier_content_magic::AbilityDefinition;
#[path = "actions_in_flight_special_action.rs"]
mod special_action;

/// One-based ordinal of the target group an ability divides a total among.
/// Target groups are offered in ability order, so this is its first group.
const DIVIDED_TARGET_GROUP: u64 = 1;

fn validate_random_discard_witnesses(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> Result<(), EngineFault> {
    let mut rng = engine.state.rng;
    for witness in &cursor.random_discard_witnesses {
        if witness.event.game != cursor.address.game
            || witness.event.rng_before != rng
            || witness.validate_transcript().is_err()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        rng = witness.event.rng_after;
    }
    Ok(())
}

fn in_flight_entry_exile(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == super::super::in_flight::InFlightSubject::ResolutionSpell(object)
            && super::super::entry_exile::is_pending(engine)
    })
}

fn valid_unannounced_modal_resolution(
    definition: &vizier_content_magic::AbilityDefinition,
    ability: &crate::state::StackAbilityState,
    stage: &crate::game::in_flight::InFlightStage,
) -> bool {
    if definition.mode_choice.is_none() {
        return false;
    }
    if definition.chooses_modes_on_resolution() {
        return ability.choices.modes.is_empty()
            && matches!(stage, crate::game::in_flight::InFlightStage::Modes { .. });
    }
    if ability.choices != crate::state::StackChoices::default() {
        return false;
    }
    match stage {
        crate::game::in_flight::InFlightStage::Modes { .. } => true,
        crate::game::in_flight::InFlightStage::Variables { choices, .. }
        | crate::game::in_flight::InFlightStage::Targets { choices, .. }
        | crate::game::in_flight::InFlightStage::Payment(choices) => {
            super::super::decision_modes::valid_choice(
                definition.mode_choice.as_deref(),
                &choices.modes,
            ) && super::super::commander_modes::valid_paid_modes(
                definition.mode_choice.as_deref(),
                &ability.captured,
                &choices.modes,
            )
        }
        crate::game::in_flight::InFlightStage::ValueChoice { .. }
        | crate::game::in_flight::InFlightStage::CoinFlipDecision { .. }
        | crate::game::in_flight::InFlightStage::EntryValues(_)
        | crate::game::in_flight::InFlightStage::TriggerOrder { .. }
        | crate::game::in_flight::InFlightStage::ObjectChoice { .. }
        | crate::game::in_flight::InFlightStage::PlayerChoice { .. }
        | crate::game::in_flight::InFlightStage::TapStateChoice { .. }
        | crate::game::in_flight::InFlightStage::TextWordChoice { .. }
        | crate::game::in_flight::InFlightStage::ManaAbilityChoice { .. }
        | crate::game::in_flight::InFlightStage::DamageOrder { .. }
        | crate::game::in_flight::InFlightStage::ReplacementChoice { .. }
        | crate::game::in_flight::InFlightStage::ObjectGroupChoice { .. }
        | crate::game::in_flight::InFlightStage::ProliferateChoice { .. }
        | crate::game::in_flight::InFlightStage::VentureChoice { .. }
        | crate::game::in_flight::InFlightStage::ComponentChoice { .. }
        | crate::game::in_flight::InFlightStage::DiscardPlacementChoice { .. } => false,
    }
}

/// The ability with the program of its one chosen mode or casting form: each
/// divides its own total (rules 601.2b and 601.2d).
fn chosen_form<'a>(
    ability: &'a AbilityDefinition,
    choices: &StackChoices,
) -> std::borrow::Cow<'a, AbilityDefinition> {
    let form = ability
        .mode_choice
        .as_ref()
        .and_then(|choice| match choices.modes.as_slice() {
            [selected] => choice.modes.iter().find(|mode| mode.ordinal == selected.0),
            [] | [_, _, ..] => None,
        });
    match form {
        Some(mode) => {
            let mut ability = ability.clone();
            ability.programs.resolution = Some(mode.program);
            std::borrow::Cow::Owned(ability)
        }
        None => std::borrow::Cow::Borrowed(ability),
    }
}

impl MagicEngine {
    pub(crate) fn validate_in_flight(&self) -> Result<(), EngineFault> {
        let Some(in_flight) = &self.in_flight else {
            return Ok(());
        };
        self.validate_in_flight_action(in_flight)
    }

    pub(in crate::game) fn validate_in_flight_action(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        self.validate_in_flight_cursor(in_flight)?;
        crate::game::batch_optional_payments::validate_history(self, in_flight)?;
        validate_random_discard_witnesses(self, in_flight)?;
        if let Some(parent) = in_flight.mana_trigger_parent()? {
            self.validate_in_flight_action(&parent)?;
        } else {
            self.validate_in_flight_subject(in_flight)?;
        }
        self.validate_in_flight_mana_sources(in_flight)?;
        let choices = match &in_flight.stage {
            Stage::Targets { choices, .. }
            | Stage::Variables { choices, .. }
            | Stage::Payment(choices) => Some(choices),
            Stage::Modes { .. } => Some(&in_flight.cast_choices),
            Stage::ValueChoice { .. }
            | Stage::CoinFlipDecision { .. }
            | Stage::EntryValues(_)
            | Stage::TriggerOrder { .. }
            | Stage::ObjectChoice { .. }
            | Stage::PlayerChoice { .. }
            | Stage::TapStateChoice { .. }
            | Stage::TextWordChoice { .. }
            | Stage::ManaAbilityChoice { .. }
            | Stage::DamageOrder { .. }
            | Stage::ReplacementChoice { .. }
            | Stage::ObjectGroupChoice { .. }
            | Stage::VentureChoice { .. }
            | Stage::ProliferateChoice { .. }
            | Stage::ComponentChoice { .. }
            | Stage::DiscardPlacementChoice { .. } => None,
        };
        if let Some(choices) = choices
            && let Some(id) = choices.offered
            && let crate::game::in_flight::InFlightSubject::Cast(object) = in_flight.subject
            && let Some(face) = self
                .card_definition(object)
                .and_then(|card| self.pack.default_face(card))
        {
            let player = in_flight.meta.player;
            let subject = in_flight.subject;
            if (crate::game::casting_abilities::named_escape(&self.pack, face, id).is_some()
                && crate::game::escape::elected(self, subject, player, choices).is_none())
                || (crate::game::casting_abilities::named_flashback(&self.pack, face, id).is_some()
                    && crate::game::flashback::elected(self, subject, player, choices).is_none())
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        if self.validate_target_authority_in_flight(in_flight)? {
            return Ok(());
        }
        match &in_flight.stage {
            super::super::in_flight::InFlightStage::ValueChoice { .. } => {
                self.validate_in_flight_value_choice(in_flight)?;
            }
            super::super::in_flight::InFlightStage::CoinFlipDecision { .. } => {
                super::super::coin_flip_life_stakes::validate(self, in_flight)?;
            }
            super::super::in_flight::InFlightStage::EntryValues(_) => {
                super::super::entry_values::validate(self, in_flight)?;
            }
            super::super::in_flight::InFlightStage::TriggerOrder { .. } => {
                super::super::trigger_order::validate(self, in_flight)?;
            }
            super::super::in_flight::InFlightStage::Modes {
                minimum,
                maximum,
                modes,
                ..
            } => {
                if !crate::game::collect_evidence_cast::valid_retained(self, in_flight) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                let expected = self.expected_in_flight_modes(in_flight)?;
                if (*minimum, *maximum, modes.as_slice())
                    != (expected.0, expected.1, expected.2.as_slice())
                {
                    return Err(EngineFault::InvalidInFlightModes);
                }
            }
            super::super::in_flight::InFlightStage::ManaAbilityChoice { .. } => {}
            super::super::in_flight::InFlightStage::Variables { variables, choices } => {
                if super::super::resolution_evaluation::bidding::request(in_flight).is_some() {
                    return super::super::resolution_evaluation::validate(self, in_flight);
                }
                if super::super::resolution_evaluation::bounded_draws::progress(in_flight).is_some()
                {
                    return super::super::resolution_evaluation::validate(self, in_flight);
                }
                if super::super::resolution_evaluation::entry_integer_pending(self) {
                    return super::super::resolution_evaluation::validate(self, in_flight);
                }
                if super::super::entry_exile::is_pending(self) {
                    super::super::entry_exile::validate(self, in_flight)?;
                    return Ok(());
                }
                super::super::resolution_number_player::validate_answerer(self, in_flight)?;
                if super::super::kicker_variable::counts_targets(self, in_flight.subject)
                    && (choices.times_kicked != 0
                        || !choices.variables.is_empty()
                        || !choices.target_groups.is_empty())
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                let expected = self.expected_in_flight_variable(in_flight)?;
                let announced = |x| {
                    crate::game::additional_cost::counted::with_beside_x(
                        self,
                        in_flight.decision_player,
                        in_flight.subject,
                        x,
                    )
                };
                if *variables != announced(expected.clone())
                    && !super::super::controlled_play::retry::initial_x_domain(
                        self,
                        in_flight.decision_player,
                        in_flight.subject,
                        &expected,
                    )
                    .is_some_and(|initial| *variables == announced(initial))
                {
                    return Err(EngineFault::InvalidInFlightVariables);
                }
                self.validate_in_flight_modes(in_flight.subject, choices)?;
            }
            super::super::in_flight::InFlightStage::ObjectChoice { candidates, chosen } => {
                if !self.validate_object_choice_in_flight(in_flight, candidates, chosen) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            super::super::in_flight::InFlightStage::Targets { .. }
            | super::super::in_flight::InFlightStage::PlayerChoice { .. } => {
                unreachable!("target authority stages validated before standard dispatch")
            }
            super::super::in_flight::InFlightStage::TapStateChoice {
                target,
                optional_untap,
            } => {
                let valid = optional_untap.as_ref().map_or_else(
                    || {
                        self.current_tap_state_choice(in_flight.subject.object())
                            == Some((in_flight.decision_player, *target))
                    },
                    |progress| {
                        self.current_optional_untap_choice(*target, progress)
                            == Some(in_flight.decision_player)
                    },
                );
                if !valid {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            super::super::in_flight::InFlightStage::TextWordChoice { target, domain } => {
                if self.current_text_word_choice(in_flight.subject.object())
                    != Some((in_flight.decision_player, *target, *domain))
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            super::super::in_flight::InFlightStage::DamageOrder {
                proposal,
                choices,
                affected,
                options,
            } => {
                let expected = if in_flight.boundary_damage.is_some() {
                    super::super::mana_damage::validate(self, in_flight)?
                } else {
                    if let super::super::in_flight::InFlightSubject::ResolutionSpell(object) =
                        in_flight.subject
                    {
                        super::super::destruction_payment::validate_damage_proposal(
                            self, object, proposal,
                        )?;
                    }
                    let super::super::prevention::DamageResolution::Choice(expected) =
                        self.damage_after_prevention(proposal.clone())?
                    else {
                        return Err(EngineFault::InvalidInFlightChoices);
                    };
                    expected
                };
                if expected.proposal != *proposal
                    || expected.choices != *choices
                    || expected.affected != *affected
                    || expected.player != in_flight.decision_player
                    || expected.options != *options
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                if let Some(crate::state::EvaluationRequest::Damage(request)) = in_flight
                    .evaluation
                    .as_ref()
                    .and_then(|evaluation| evaluation.requests.front())
                    && request.progress.as_deref() != Some(expected.progress.as_ref())
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            super::super::in_flight::InFlightStage::ReplacementChoice { .. } => {
                self.validate_in_flight_replacement(in_flight)?;
            }
            super::super::in_flight::InFlightStage::ObjectGroupChoice { .. } => {
                if super::super::entry_exile::is_pending(self) {
                    super::super::entry_exile::validate(self, in_flight)?;
                } else {
                    self.validate_in_flight_object_group(in_flight)?;
                }
            }
            super::super::in_flight::InFlightStage::ProliferateChoice { .. }
            | super::super::in_flight::InFlightStage::VentureChoice { .. } => {
                super::super::resolution_evaluation::validate(self, in_flight)?;
            }
            super::super::in_flight::InFlightStage::ComponentChoice {
                source,
                candidates,
                chosen,
            } => {
                if super::super::resolution_evaluation::outside_card::pending(self) {
                    super::super::resolution_evaluation::validate(self, in_flight)?;
                } else {
                    self.validate_in_flight_component_choice(
                        in_flight, *source, candidates, *chosen,
                    )?;
                }
            }
            super::super::in_flight::InFlightStage::DiscardPlacementChoice { .. } => {
                self.validate_in_flight_discard_placement(in_flight)?;
            }
            super::super::in_flight::InFlightStage::Payment(choices) => {
                self.validate_in_flight_payment(in_flight, choices)?;
            }
        }
        Ok(())
    }

    fn expected_in_flight_modes(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
    ) -> Result<(u32, u32, Vec<crate::state::ModeId>), EngineFault> {
        let expected = if let Some(question) = self.active_mana_trigger_question(in_flight)? {
            (1, 1, question.mode_ids())
        } else if let Some(expected) = crate::game::offered_cost::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::mutate::mode_contract(self, in_flight) {
            expected
        } else if let Some(modes) =
            super::super::resolution_evaluation::exile_play::faces::expected(self, in_flight)
        {
            (1, 1, modes)
        } else if let Some(modes) =
            super::super::controlled_play::land::expected_modes(self, in_flight)
        {
            (1, 1, modes)
        } else if let Some(modes) = super::super::cascade::expected_face_modes(self, in_flight) {
            (1, 1, modes)
        } else if let Some(expected) =
            super::super::adventure_layout::mode_contract(self, in_flight)
        {
            expected
        } else if let super::super::in_flight::InFlightSubject::Cast(object) = in_flight.subject
            && in_flight.cast_face.is_none()
            && self
                .card_definition(object)
                .is_some_and(|card| self.pack.split_halves(card).is_some())
        {
            (
                1,
                1,
                self.split_cast_modes(object, in_flight.decision_player),
            )
        } else if let super::super::in_flight::InFlightSubject::ResolutionSpell(object) =
            in_flight.subject
        {
            super::super::mode::resolution::spell_contract(self, object, in_flight.decision_player)?
        } else if let Some(expected) = super::super::blitz::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::web_slinging::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::surge::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::emerge::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::prowl::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::freerunning::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::spectacle::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::dash::mode_contract(self, in_flight) {
            expected
        } else if let super::super::in_flight::InFlightSubject::Cast(object) = in_flight.subject
            && super::super::casualty::cost(self, object).is_some()
        {
            (
                1,
                1,
                super::super::casualty::cast_modes(self, object, in_flight.decision_player),
            )
        } else if matches!(in_flight.subject, super::super::in_flight::InFlightSubject::Cast(object) if super::super::offspring::cost(self, object).is_some())
        {
            (1, 1, super::super::offspring::CAST_OPTIONS.to_vec())
        } else if let Some(expected) = super::super::warp::mode_contract(self, in_flight) {
            expected
        } else if let Some(expected) = super::super::sneak::mode_contract(self, in_flight) {
            expected
        } else if matches!(in_flight.subject, super::super::in_flight::InFlightSubject::Cast(object) if super::super::evoke::cost_id(self, object).is_some())
        {
            (1, 1, super::super::evoke::CAST_OPTIONS.to_vec())
        } else if matches!(in_flight.subject, super::super::in_flight::InFlightSubject::Cast(object) if super::super::bestow::cost_id(self, object).is_some())
        {
            (1, 1, vec![crate::state::ModeId(1), crate::state::ModeId(2)])
        } else {
            let Some(ability) = self.ability_for_subject(in_flight.subject) else {
                return Err(EngineFault::InvalidInFlightModes);
            };
            let Some(choice) = ability.mode_choice.as_ref() else {
                return Err(EngineFault::InvalidInFlightModes);
            };
            // The discard instruction fixes this form before X or targets.
            // A recipient cannot turn it into a selectable mode.
            if choice.branch == Some(vizier_content_magic::CastingBranch::Madness) {
                return Err(EngineFault::InvalidInFlightModes);
            }
            let modes = self.offered_modes(in_flight.subject, ability);
            let (minimum, maximum) = self.offered_mode_bounds(
                choice,
                in_flight.subject,
                in_flight.decision_player,
                modes.len(),
            );
            (minimum, maximum, modes)
        };
        Ok(expected)
    }

    fn validate_in_flight_payment(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
        choices: &StackChoices,
    ) -> Result<(), EngineFault> {
        if super::super::morph::valid_cast_cursor(self, in_flight) {
            return Ok(());
        }
        if super::super::teamwork_announcement::offer(self, in_flight.subject, choices)
            .precedes_targets()
        {
            return if choices == &StackChoices::default()
                && in_flight.activated_mana_abilities.is_empty()
                && in_flight.spent_floating.is_empty()
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        if in_flight.evaluation.as_ref().is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(
                    crate::state::EvaluationRequest::ManaPayment(_)
                        | crate::state::EvaluationRequest::CounterPayment(_)
                )
            )
        }) {
            return super::super::resolution_evaluation::validate(self, in_flight);
        }

        if let super::super::in_flight::InFlightSubject::ResolutionSpell(object) = in_flight.subject
            && let Some(payer) =
                super::super::destruction_life_payment::current_payer(self, object, choices)
        {
            return if payer == in_flight.decision_player {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        if let super::super::in_flight::InFlightSubject::ResolutionAbility(object) =
            in_flight.subject
            && let Some(payer) = super::super::triggers::each_player_damage_payment::current_payer(
                self, object, choices,
            )
            .or_else(|| {
                super::super::combat_target_payment::current_ability_payer(self, object, choices)
            })
        {
            return if payer == in_flight.decision_player
                && (self.rules_query().is_resolving_object(object)
                    || (self.active_flow().stack.resolving.is_none()
                        && self.stack_objects().last() == Some(&object)))
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        if matches!(in_flight.subject,
            super::super::in_flight::InFlightSubject::ResolutionAbility(object)
            if super::super::draw_choose_cards_pay_life::is_ability(self, object))
        {
            return super::super::draw_choose_cards_pay_life::payment_queue(self, in_flight)
                .map(|_| ())
                .ok_or(EngineFault::InvalidInFlightChoices);
        }
        if let super::super::in_flight::InFlightSubject::ResolutionAbility(object) =
            in_flight.subject
            && let Some(payment) =
                super::super::combat_target_payment::current_payment(self, object)
        {
            return if payment.player == in_flight.decision_player
                && super::super::combat_target_payment::valid_payment_choices(self, object, choices)
                && self.rules_query().is_resolving_object(object)
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        if let super::super::in_flight::InFlightSubject::ResolutionAbility(object) =
            in_flight.subject
            && let Some(valid) = super::super::resolution_payment_stage::validate_locked_payment(
                self,
                object,
                in_flight.decision_player,
                choices,
            )
        {
            return if valid
                && (self.rules_query().is_resolving_object(object)
                    || (self.active_flow().stack.resolving.is_none()
                        && self.stack_objects().last() == Some(&object)))
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        if let super::super::in_flight::InFlightSubject::ResolutionAbility(object) =
            in_flight.subject
            && let Some(payer_matches) = super::super::resolution_payment_stage::mana_payer_matches(
                self,
                object,
                in_flight.decision_player,
            )
            .or_else(|| {
                super::super::counter_unless_paid::current_resolution_ability(self, object)
                    .map(|payment| payment.player == in_flight.decision_player)
            })
            .or_else(|| {
                super::super::triggers::destroy_unless_paid::current_payer(self, object)
                    .map(|payer| payer == in_flight.decision_player)
            })
        {
            return if choices == &StackChoices::default()
                && payer_matches
                && (self.rules_query().is_resolving_object(object)
                    || (self.active_flow().stack.resolving.is_none()
                        && self.stack_objects().last() == Some(&object)))
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightChoices)
            };
        }
        let super::super::in_flight::InFlightSubject::ResolutionSpell(object) = in_flight.subject
        else {
            let caster =
                if let super::super::in_flight::InFlightSubject::Cast(object) = in_flight.subject {
                    crate::game::cast_method::controller(self, object, in_flight.meta.player)
                } else {
                    in_flight.meta.player
                };
            return self.validate_in_flight_choices(in_flight.subject, caster, choices);
        };
        let valid = super::super::resolution_staged_spell::current_payment_choices(self, object)
            .as_ref()
            == Some(choices)
            || super::super::repeated_graveyard_choice::current_payment_choices(self, object)
                .as_ref()
                == Some(choices)
            || super::super::combat_target_payment::valid_payment_choices(self, object, choices)
            || super::super::destruction_payment::valid_payment_choices(self, object, choices)
            || super::super::destruction_life_payment::valid_payment_choices(self, object, choices)
            || super::super::counter_unless_paid::current(self, object).is_some()
                && choices == &StackChoices::default();
        if valid {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        }
    }

    fn validate_in_flight_value_choice(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        if super::super::resolution_each_player_ante::is_pending(self, in_flight) {
            return super::super::resolution_each_player_ante::validate(self, in_flight);
        }
        if in_flight.evaluation.is_none() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        super::super::resolution_evaluation::validate(self, in_flight)
    }

    fn validate_in_flight_cursor(
        &self,
        in_flight: &crate::game::in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        in_flight.validate_fence_in(self)?;
        super::super::payment::assist::validate(self, in_flight)?;
        if in_flight.boundary_damage.is_some()
            && !matches!(
                in_flight.stage,
                super::super::in_flight::InFlightStage::DamageOrder { .. }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        super::super::resolution_evaluation::validate(self, in_flight)?;
        if in_flight.meta.actor.0 == 0 {
            return Err(EngineFault::InvalidInFlightCast);
        }
        Ok(())
    }

    fn validate_in_flight_component_choice(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
        source: Option<ObjectId>,
        candidates: &[crate::state::CardComponentId],
        chosen: Option<crate::state::CardComponentId>,
    ) -> Result<(), EngineFault> {
        let unique = candidates.iter().copied().collect::<BTreeSet<_>>();
        let current = super::super::resolution_evaluation::replacement_effect(self, in_flight)
            .and_then(|effect| {
                super::super::outside_game_replacement::current_choice(self, effect)
            });
        if candidates.is_empty()
            || unique.len() != candidates.len()
            || chosen.is_some_and(|value| !candidates.contains(&value))
            || candidates
                .iter()
                .any(|value| self.state.components.get(*value).is_none())
            || current
                .as_ref()
                .is_none_or(|(player, expected_source, expected)| {
                    *player != in_flight.decision_player
                        || *expected_source != source
                        || expected != candidates
                })
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }

    fn validate_in_flight_mana_sources(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        let mut original;
        let in_flight = if let Some(progress) = in_flight.boundary_damage.as_deref() {
            original = in_flight.clone();
            original.decision_player = progress.player;
            original.stage = match &progress.resume {
                super::super::mana_damage::BoundaryDamageResume::Payment(choices) => {
                    super::super::in_flight::InFlightStage::Payment((**choices).clone())
                }
                super::super::mana_damage::BoundaryDamageResume::ForcedMana(lands) => {
                    super::super::in_flight::InFlightStage::ManaAbilityChoice {
                        lands: lands.clone(),
                    }
                }
                super::super::mana_damage::BoundaryDamageResume::Command => original.stage,
            };
            &original
        } else {
            in_flight
        };
        if matches!(
            in_flight.stage,
            super::super::in_flight::InFlightStage::ManaAbilityChoice { .. }
        ) {
            return super::super::forced_mana_transfer::validate_in_flight(self, in_flight);
        }
        let staged = super::super::payment::assist::caster_after_assistant(self, in_flight)
            .map_err(|_| EngineFault::InvalidInFlightSources)?;
        let payment_state = staged.as_ref().unwrap_or(self);
        let available = payment_state.payment_mana_candidates(
            in_flight.decision_player,
            in_flight.subject,
            in_flight
                .activated_mana_abilities
                .iter()
                .any(|activation| activation.sacrifice.is_some()),
        );
        let unique_sources = in_flight
            .activated_mana_abilities
            .iter()
            .map(|activation| super::super::payment::delve::source_key(*activation))
            .collect::<BTreeSet<_>>();
        // Only a source that is named twice needs the look up.
        let repeats = in_flight
            .activated_mana_abilities
            .iter()
            .filter(|_| unique_sources.len() < in_flight.activated_mana_abilities.len())
            .filter(|activation| payment_state.mana_source_repeats(**activation))
            .collect::<Vec<_>>();
        let repeated = repeats.len()
            - repeats
                .iter()
                .map(|activation| super::super::payment::delve::source_key(**activation))
                .collect::<BTreeSet<_>>()
                .len();
        if unique_sources.len() + repeated != in_flight.activated_mana_abilities.len()
            || !in_flight.source_mana_rewards.keys().all(|source| {
                unique_sources
                    .iter()
                    .any(|(used, delve, _)| used == source && !delve)
            })
            || !in_flight.activated_mana_abilities.iter().all(|activation| {
                available.contains(activation)
                    || super::super::payment::delve::is_delve(*activation)
            })
            || payment_state
                .mana_after_payment_activations_for_subject(
                    in_flight.decision_player,
                    in_flight.subject,
                    &in_flight.activated_mana_abilities,
                    &in_flight.activated_special_mana,
                )
                .is_none()
        {
            return Err(EngineFault::InvalidInFlightSources);
        }
        for activation in &in_flight.activated_mana_abilities {
            if !super::super::payment::delve::is_delve(*activation)
                && let Some(accepted) = in_flight.source_mana_rewards.get(&activation.source)
                && !payment_state.mana_trigger_elections_valid(
                    in_flight.decision_player,
                    *activation,
                    accepted,
                )?
            {
                return Err(EngineFault::InvalidInFlightSources);
            }
        }
        Ok(())
    }

    fn validate_in_flight_subject(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
    ) -> Result<(), EngineFault> {
        match in_flight.subject {
            super::super::in_flight::InFlightSubject::PlayLand(_) => {
                return super::super::land_entry_values::validate_cursor(self, in_flight);
            }
            super::super::in_flight::InFlightSubject::ReturnEntry(_) => {
                return super::super::linked_exile::entry::validate(self, in_flight);
            }
            super::super::in_flight::InFlightSubject::TriggerPlacement(_) => {
                super::super::trigger_order::validate(self, in_flight)?;
            }
            super::super::in_flight::InFlightSubject::Cast(object)
            | super::super::in_flight::InFlightSubject::CastBack(object) => {
                if !self.valid_cast_source_region(in_flight, object) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                if !self.valid_activation_subject(in_flight, activation) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                if let super::super::in_flight::InFlightStage::TapStateChoice {
                    target,
                    optional_untap: None,
                } = &in_flight.stage
                {
                    return (self.current_tap_state_choice(object)
                        == Some((in_flight.decision_player, *target)))
                    .then_some(())
                    .ok_or(EngineFault::InvalidInFlightCast);
                }
                if matches!(
                    in_flight.stage,
                    super::super::in_flight::InFlightStage::PlayerChoice {
                        purpose: super::super::in_flight::PlayerChoicePurpose::ResolutionOpponent,
                        ..
                    }
                ) && in_flight
                    .evaluation
                    .as_ref()
                    .and_then(crate::game::resolution_evaluation::public_library_piles::request)
                    .is_none()
                {
                    return self
                        .current_resolution_opponent_choice(object)
                        .map(|_| ())
                        .ok_or(EngineFault::InvalidInFlightCast);
                }
                if matches!(
                    in_flight.stage,
                    super::super::in_flight::InFlightStage::DamageOrder { .. }
                ) {
                    if !super::in_flight_subject::valid_damage_order_subject(
                        self, in_flight, object,
                    ) {
                        return Err(EngineFault::InvalidInFlightCast);
                    }
                    return Ok(());
                }
                let valid = self
                    .rules_query()
                    .resolution_object(object)
                    .is_some_and(|state| match &state.role {
                        ObjectRole::StackAbility(ability) => {
                            self.pack.catalog().ability(ability.definition).is_some_and(
                                |definition| {
                                    !definition.targets.is_empty()
                                        && ability.choices.target_groups.is_empty()
                                        || valid_unannounced_modal_resolution(
                                            definition,
                                            ability,
                                            &in_flight.stage,
                                        )
                                        || definition.resolution_payment.is_some()
                                        || definition.resolution_sacrifice.is_some()
                                },
                            )
                                || super::super::copy_spell::current_target_context(self, object)
                                .is_some()
                                || super::super::resolution_evaluation::stack_copy::pending(in_flight)
                                || super::super::resolution_evaluation::retarget::pending(in_flight)
                                || matches!(in_flight.stage, super::super::in_flight::InFlightStage::Targets { .. })
                                    && super::super::target_reassignment::current_target_context(self, object)
                                        .is_some()
                                || super::super::marked_land::cleanup_candidates(self, ability)
                                    .is_some()
                                || super::super::combat_partition::is_ability(self, ability)
                                || super::super::object_choice::payment_object_choice_pending(self, object)
                                || super::super::library_top_reorder::decision_player(self, object)
                                    .is_some()
                                || super::super::library_top_exile::decision_player(self, object)
                                    .is_some()
                                || matches!(&in_flight.stage,
                                    super::super::in_flight::InFlightStage::Payment(choices)
                                    if super::super::triggers::each_player_damage_payment::current_payer(
                                        self, object, choices,
                                    ) == Some(in_flight.decision_player)
                                    || super::super::combat_target_payment::current_ability_payer(
                                        self, object, choices,
                                    ) == Some(in_flight.decision_player)
                                    || super::super::triggers::destroy_unless_paid::current_payer(
                                        self, object,
                                    ) == Some(in_flight.decision_player))
                                || super::super::resolution_evaluation::is_resolving(self, object)
                                || super::super::resolution_object_set_choice::is_selection_subject(self, in_flight.subject)
                                || super::super::commander_redirect::pending_choice(self).is_some()
                                || current_object_choice(self, object).is_some()
                                || super::super::optional_resolution::choice(self, object, ability)
                                    .is_some()
                                || super::super::optional_attachment::choice(self, ability)
                                    .is_some()
                                || super::super::optional_destruction::choice(self, ability)
                                    .is_some()
                                || super::super::counter_unless_paid::is_active_resolution_ability(
                                    self, object,
                                )
                                || super::super::forced_sacrifice::current_choice(self, object)
                                    .is_some()
                                || super::super::chosen_hand_discard::current_choice(self, object)
                                    .is_some()
                                || matches!(&in_flight.stage,
                                    super::super::in_flight::InFlightStage::DiscardPlacementChoice {
                                        source: Some(source), cards,
                                    } if super::super::chosen_hand_discard::group::current_placement(self, object)
                                        .is_some_and(|(player, origin, offered)| {
                                            player == in_flight.decision_player
                                                && origin == *source
                                                && offered == *cards
                                        }))
                                || super::super::any_player_sacrifice_damage::current_choice(
                                    self, object,
                                )
                                .is_some()
                                || self.current_text_word_choice(object).is_some()
                                || super::super::face_down_cast::current_choice(self, object)
                                    .is_some()
                                || super::super::cascade::current_candidates(self, object).is_some()
                                || super::super::linked_keyword_cast::current_candidates(self, object).is_some()
                                || super::super::linked_exile_mana::cursor_matches(self, in_flight, object)
                                || super::super::delayed_free_cast::current_candidates(self, object)
                                    .is_some()
                                || super::super::draw_choose_cards_pay_life::pending(self)
                                || super::super::library_search::current_candidates(self, object)
                                    .is_some()
                                || super::super::target_hand_search::valid_direct_cursor(
                                    self, in_flight,
                                )
                                || self
                                    .resolution_effect_variable(object)
                                    .is_ok_and(|value| value.is_some())
                        }
                        ObjectRole::Spell(_) => {
                            super::super::resolution_each_player_ante::is_pending(self, in_flight)
                                || super::super::cascade::current_candidates(self, object).is_some()
                                || super::super::resolution_evaluation::is_resolving(self, object)
                                || super::super::library_search::current_candidates(self, object)
                                    .is_some()
                                || super::super::repeated_graveyard_choice::is_in_flight(
                                    self, object,
                                )
                                || super::super::ordered_zone_move::current_candidates(
                                    self,
                                    object,
                                    &[],
                                )
                                .is_some()
                        }
                        ObjectRole::InherentAbility(_) => super::super::resolution_evaluation::is_resolving(self, object),
                        ObjectRole::ZoneCard
                        | ObjectRole::Permanent(_)
                        | ObjectRole::Emblem { .. } => false,
                    });
                if !valid {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                if !self.valid_resolution_spell_subject(object, &in_flight.stage) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::SpecialAction(effect) => {
                special_action::validate(self, in_flight, effect)?;
            }
            super::super::in_flight::InFlightSubject::TurnUntap(source) => {
                if !self.valid_untap_choice_subject(source, in_flight) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::CombatDamage
            | super::super::in_flight::InFlightSubject::CombatDamageAssignment => {
                if !matches!(
                    in_flight.stage,
                    super::super::in_flight::InFlightStage::DamageOrder { .. }
                ) || self.active_flow().combat.is_none()
                {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::CombatDeclaration => {
                if !super::super::combat_declaration_payment::is_pending(self, in_flight) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::TurnBoundary => {
                if !self.valid_turn_boundary_subject(in_flight) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
            super::super::in_flight::InFlightSubject::OpeningHand => {
                if !super::super::opening_battlefield::valid_opening_stage(in_flight) {
                    return Err(EngineFault::InvalidInFlightCast);
                }
            }
        }
        Ok(())
    }

    fn valid_activation_subject(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
        activation: super::super::AbilityActivation,
    ) -> bool {
        if super::super::morph::is_cast_subject(self, activation) {
            return super::super::morph::valid_cast_cursor(self, in_flight);
        }
        super::super::attached_restriction_ignore::valid_cursor(self, in_flight, activation)
            || super::super::suspend::valid_cursor(self, in_flight, activation)
            || (matches!(
                in_flight.stage,
                super::super::in_flight::InFlightStage::Modes { .. }
            ) && self
                .active_mana_trigger_question(in_flight)
                .is_ok_and(|question| question.is_some()))
            || self
                .effective_activated_ability_definition(
                    activation.source,
                    activation.ability_ordinal,
                )
                .is_some_and(|ability| {
                    self.begun_activation_can_pay(in_flight.meta.player, activation, ability)
                })
    }

    fn valid_cast_source_region(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
        object: ObjectId,
    ) -> bool {
        let player = if matches!(
            in_flight.subject,
            super::super::in_flight::InFlightSubject::Cast(_)
        ) {
            super::super::cast_method::controller(self, object, in_flight.meta.player)
        } else {
            in_flight.meta.player
        };
        if !super::super::aftermath::selected_allowed(self, object, player) {
            return false;
        }
        if matches!(
            in_flight.subject,
            super::super::in_flight::InFlightSubject::CastBack(_)
        ) && self.card_definition(object).is_some_and(|definition| {
            self.pack.modal_back_face(definition).is_none()
                && vizier_content_magic::prototype_face(self.pack.catalog(), definition).is_none()
        }) {
            return super::super::disturb::can_cast(self, object, player)
                || super::super::converted_cast::can_elect(self, object, player);
        }
        self.object_in_player_region(object, ZoneKind::Hand, player)
            || super::super::commander_cast::can_cast(self, player, object)
            || super::super::delayed_free_cast::casting_player(self, in_flight.subject).is_some()
            // An offer of a resolving instruction permits the cast itself.
            || super::super::resolution_evaluation::draw_cast::cast_context(self, object, player)
                .is_some()
            || super::super::cascade::is_free_cast(self, object)
            || super::super::library_top_permission::can_cast(
                self,
                player,
                object,
                matches!(
                    in_flight.subject,
                    super::super::in_flight::InFlightSubject::CastBack(_)
                ),
            )
            || super::super::exile_play_permission::allows_face(
                self,
                player,
                object,
                matches!(
                    in_flight.subject,
                    super::super::in_flight::InFlightSubject::CastBack(_)
                ),
            )
            || super::super::graveyard_spell_permission::can_start(
                self,
                player,
                object,
                matches!(
                    in_flight.subject,
                    super::super::in_flight::InFlightSubject::CastBack(_)
                ),
                &in_flight.cast_choices,
            )
            || (matches!(
                in_flight.subject,
                super::super::in_flight::InFlightSubject::Cast(_)
            ) && (self.object_in_player_region(object, ZoneKind::Graveyard, player)
                && super::super::mutate::definition(self.rules_query(), object)
                    .is_some_and(|value| value.from_graveyard)
                || super::super::blitz::graveyard_allowed(self, object, player)
                || super::super::warp::graveyard_allowed(self, object, player)
                || super::super::escape::can_cast(self, object, player)
                || super::super::flashback::can_cast(self, object, player)
                || super::super::graveyard_power_cast::can_cast(self, object, player)
                || super::super::jump_start::can_cast(self, object, player)
                || super::super::graveyard_discard::can_cast(self, object, player)
                || super::super::retrace::can_cast(self, object, player)
                || super::super::mayhem::can_play(self, object, player)
                || super::super::aftermath::can_cast(self, object, player)
                || super::super::foretell::can_cast(self, object, player)
                || super::super::madness::cast_source(self, object, player).is_some()
                || super::super::miracle::cast_source(self, object, player).is_some()))
    }

    fn valid_turn_boundary_subject(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
    ) -> bool {
        if super::super::combat_attack_payment::is_pending(self, in_flight) {
            return self.active_flow().turn.step == Some(crate::state::StepKind::DeclareAttackers);
        }
        if matches!(
            in_flight.stage,
            super::super::in_flight::InFlightStage::ObjectChoice { .. }
        ) {
            // Rule 704.5j is the boundary-owned object choice. Its live group
            // must still exist and still belong to the deciding player.
            return super::super::legend_rule::pending_anchor(self)
                .and_then(|anchor| super::super::legend_rule::current_choice(self, anchor))
                .is_some_and(|(player, _)| player == in_flight.decision_player);
        }
        if matches!(
            in_flight.stage,
            super::super::in_flight::InFlightStage::PlayerChoice { .. }
        ) {
            return super::super::battle::protector_choice(&self.state, self.rules_query())
                .is_some_and(|choice| choice.controller == in_flight.decision_player);
        }
        in_flight.boundary_damage.is_some()
            || matches!(
                in_flight.stage,
                super::super::in_flight::InFlightStage::ReplacementChoice { .. }
                    | super::super::in_flight::InFlightStage::ObjectGroupChoice { .. }
                    | super::super::in_flight::InFlightStage::DiscardPlacementChoice { .. }
            )
    }

    fn valid_resolution_spell_subject(
        &self,
        object: ObjectId,
        stage: &super::super::in_flight::InFlightStage,
    ) -> bool {
        match stage {
            super::super::in_flight::InFlightStage::EntryValues(progress) => {
                super::super::entry_values::declarations(self, object, progress.copy.as_ref())
                    .is_some()
            }
            super::super::in_flight::InFlightStage::Modes { .. } => {
                super::super::entry_characteristics::choice(self, object).is_some()
                    || super::super::mutate::is_mutating(self.rules_query(), object)
                    || super::super::mode::resolution::spell_menu(self, object).is_some()
            }
            super::super::in_flight::InFlightStage::Variables { .. } => {
                super::super::entry_life_payment::has_choice(self, object)
                    || in_flight_entry_exile(self, object)
                    || super::super::resolution_evaluation::entry_integer_pending(self)
                    || super::super::entry_stored_integer::choice(self, object)
                        .is_ok_and(|choice| choice.is_some())
                    || self
                        .resolution_effect_variable(object)
                        .is_ok_and(|value| value.is_some())
            }
            super::super::in_flight::InFlightStage::DamageOrder { .. } => self
                .state
                .objects()
                .get(object)
                .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_))),
            super::super::in_flight::InFlightStage::CoinFlipDecision { .. } => self
                .state
                .objects()
                .get(object)
                .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_))),
            super::super::in_flight::InFlightStage::TapStateChoice { .. } => {
                self.current_tap_state_choice(object).is_some()
            }
            super::super::in_flight::InFlightStage::TextWordChoice { .. } => {
                self.current_text_word_choice(object).is_some()
            }
            super::super::in_flight::InFlightStage::ObjectChoice { chosen, .. } => {
                (chosen.is_empty()
                    && self
                        .current_combat_reassignment_candidates(object)
                        .is_some())
                    || super::super::object_choice::payment_object_choice_pending(self, object)
                    || super::super::bolster::current_spell_candidates(self, object).is_some()
                    || super::super::amass::current_spell_candidates(self, object).is_some()
                    || super::super::resolution_staged_spell::current_sacrifice_candidates(
                        self, object,
                    )
                    .is_some()
                    || super::super::resolution_staged_spell::current_object_choice(self, object)
                        .is_some()
                    || super::super::resolution_object_choice::current_object_choice(self, object)
                        .is_some()
                    || super::super::copy_entry::current_candidates(self, object, chosen).is_some()
                    || super::super::controlled_play::current_candidates(self, object).is_some()
                    || super::super::library_search::current_candidates_with_chosen(
                        self, object, chosen,
                    )
                    .is_some()
                    || super::super::library_top_reorder::current_candidates(self, object, chosen)
                        .is_some()
                    || super::super::repeated_graveyard_choice::current_candidates(
                        self, object, chosen,
                    )
                    .is_some()
                    || super::super::ordered_zone_move::current_candidates(self, object, chosen)
                        .is_some()
                    || super::super::plot_library::current_candidates(self, object).is_some()
                    || super::super::resolution_evaluation::discard_candidates(self, object, chosen)
                        .is_some()
                    || super::super::library_top_exile::handles_object_choice(self, object)
            }
            super::super::in_flight::InFlightStage::Targets { .. } => {
                super::super::resolution_evaluation::entry_integer_pending(self)
                    || self
                        .in_flight
                        .as_ref()
                        .is_some_and(super::super::resolution_evaluation::stack_copy::pending)
                    || self
                        .in_flight
                        .as_ref()
                        .is_some_and(super::super::resolution_evaluation::retarget::pending)
                    || super::super::copy_spell::current_target_context(self, object).is_some()
                    || super::super::target_reassignment::current_target_context(self, object)
                        .is_some()
            }
            super::super::in_flight::InFlightStage::Payment(_) => {
                super::super::resolution_staged_spell::current_payment_choices(self, object)
                    .is_some()
                    || super::super::repeated_graveyard_choice::current_payment_choices(
                        self, object,
                    )
                    .is_some()
                    || super::super::combat_target_payment::is_active(self, object)
                    || super::super::destruction_payment::is_active(self, object)
                    || super::super::destruction_life_payment::is_active(self, object)
                    || super::super::counter_unless_paid::current(self, object).is_some()
                    || super::super::draw_choose_cards_pay_life::pending(self)
            }
            super::super::in_flight::InFlightStage::ManaAbilityChoice { .. } => {
                super::super::forced_mana_transfer::is_current(self, object)
            }
            super::super::in_flight::InFlightStage::ObjectGroupChoice { .. } => {
                super::super::resolution_object_set_choice::current_choice(self, object).is_some()
                    || super::super::commander_redirect::pending_choice(self).is_some()
                    || super::super::resolution_evaluation::devour::pending(self)
                    || in_flight_entry_exile(self, object)
                    || super::super::chosen_hand_discard::current_choice(self, object).is_some()
                    || super::super::multiplayer_group_history::current_choice(self, object)
                        .is_some()
                    || super::super::draw_choose_cards_pay_life::current_choice(self, object)
                        .is_some()
            }
            super::super::in_flight::InFlightStage::DiscardPlacementChoice { .. } => {
                super::super::multiplayer_group_history::current_discard_placement(self, object)
                    .is_some()
                    || super::super::chosen_hand_discard::is_spell(self, object)
                    || super::super::resolution_evaluation::valid_discard_spell_placement(
                        self, object,
                    )
            }
            super::super::in_flight::InFlightStage::ReplacementChoice {
                proposal: super::super::in_flight::RuleReplacementProposal::TokenCreation { .. },
                ..
            } => self
                .in_flight
                .as_ref()
                .is_some_and(super::super::resolution_evaluation::token_order::active),
            // Named so a new stage must decide whether spells can suspend in it.
            super::super::in_flight::InFlightStage::ValueChoice { .. }
            | super::super::in_flight::InFlightStage::TriggerOrder { .. }
            | super::super::in_flight::InFlightStage::ProliferateChoice { .. }
            | super::super::in_flight::InFlightStage::VentureChoice { .. }
            | super::super::in_flight::InFlightStage::PlayerChoice { .. }
            | super::super::in_flight::InFlightStage::ReplacementChoice { .. }
            | super::super::in_flight::InFlightStage::ComponentChoice { .. } => false,
        }
    }

    pub(in crate::game) fn expected_in_flight_variable(
        &self,
        in_flight: &super::super::in_flight::InFlightAction,
    ) -> Result<super::super::PendingVariable, EngineFault> {
        if matches!(&in_flight.stage, super::super::in_flight::InFlightStage::Variables { choices, .. } if choices.casualty_paid.is_paid())
            && super::super::casualty_variable::is_variable(self, in_flight.subject)
        {
            return super::super::casualty_variable::variable_range(
                self,
                in_flight.meta.player,
                in_flight.subject,
            )?
            .ok_or(EngineFault::InvalidInFlightVariables);
        }
        if let super::super::in_flight::InFlightStage::Variables { choices, .. } = &in_flight.stage
            && super::super::kicker_variable::awaits(self, in_flight.subject, choices)
        {
            return self
                .elected_x_range(in_flight.decision_player, in_flight.subject, choices)?
                .ok_or(EngineFault::InvalidInFlightVariables);
        }
        if super::super::resolution_evaluation::entry_integer_pending(self) {
            return super::super::resolution_evaluation::entry_integer_variable(self, in_flight);
        }
        match in_flight.subject {
            super::super::in_flight::InFlightSubject::Cast(object) => self
                .payable_x_range(
                    super::super::delayed_free_cast::casting_player(self, in_flight.subject)
                        .unwrap_or_else(|| {
                            super::super::cast_method::controller(
                                self,
                                object,
                                in_flight.meta.player,
                            )
                        }),
                    object,
                )?
                .ok_or(EngineFault::InvalidInFlightVariables),
            super::super::in_flight::InFlightSubject::CastBack(_) => self
                .payable_variable_range(in_flight.meta.player, in_flight.subject)?
                .ok_or(EngineFault::InvalidInFlightVariables),
            subject @ super::super::in_flight::InFlightSubject::ActivatedAbility(_) => self
                .payable_variable_range(in_flight.meta.player, subject)?
                .ok_or(EngineFault::InvalidInFlightVariables),
            super::super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                self.resolution_effect_variable(object)?.map_or_else(
                    || {
                        self.payable_variable_range(in_flight.decision_player, in_flight.subject)
                            .and_then(|value| value.ok_or(EngineFault::InvalidInFlightVariables))
                    },
                    Ok,
                )
            }
            super::super::in_flight::InFlightSubject::ResolutionSpell(object) => {
                self.resolution_effect_variable(object)?.map_or_else(
                    || {
                        if let Some((_, _, maximum)) =
                            super::super::entry_life_payment::choice(self, object)
                        {
                            return Ok(super::super::PendingVariable {
                                allowed_values: Vec::new(),
                                id: crate::state::VariableId(0),
                                minimum: CheckedI64::new(0),
                                maximum: CheckedI64::new(maximum),
                            });
                        }
                        let (_, choice) = super::super::entry_stored_integer::choice(self, object)?
                            .ok_or(EngineFault::InvalidInFlightVariables)?;
                        Ok(super::super::PendingVariable {
                            allowed_values: Vec::new(),
                            id: crate::state::VariableId(0),
                            minimum: CheckedI64::new(choice.minimum),
                            maximum: CheckedI64::new(choice.maximum),
                        })
                    },
                    Ok,
                )
            }
            super::super::in_flight::InFlightSubject::ReturnEntry(_)
            | super::super::in_flight::InFlightSubject::SpecialAction(_)
            | super::super::in_flight::InFlightSubject::PlayLand(_)
            | super::super::in_flight::InFlightSubject::TurnUntap(_)
            | super::super::in_flight::InFlightSubject::CombatDamage
            | super::super::in_flight::InFlightSubject::CombatDamageAssignment
            | super::super::in_flight::InFlightSubject::CombatDeclaration
            | super::super::in_flight::InFlightSubject::TurnBoundary
            | super::super::in_flight::InFlightSubject::TriggerPlacement(_)
            | super::super::in_flight::InFlightSubject::OpeningHand => {
                Err(EngineFault::InvalidInFlightVariables)
            }
        }
    }

    pub(in crate::game) fn validate_in_flight_choices(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        caster: vizier_core::PlayerId,
        choices: &StackChoices,
    ) -> Result<(), EngineFault> {
        self.validate_in_flight_variables(subject, caster, choices)?;
        self.validate_in_flight_modes(subject, choices)?;
        let expected = self.legal_target_groups_for_subject_with_choices(subject, choices);
        if matches!(subject, super::super::in_flight::InFlightSubject::Cast(_))
            && let Some(ability) = self.ability_for_subject(subject)
            && !super::super::kicker_variable::valid_targets(ability, choices)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if choices.target_groups.len() != expected.len() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        for group in &choices.target_groups {
            let expected_group = expected
                .iter()
                .find(|value| value.id == group.restriction.0)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let count = u32::try_from(group.targets.len())
                .map_err(|_| EngineFault::InvalidInFlightChoices)?;
            if count < expected_group.minimum
                || count > expected_group.maximum
                || group.targets.iter().any(|target| match target {
                    crate::state::TargetRef::Player(player) => !expected_group
                        .legal_targets
                        .contains(&Target::Player(*player)),
                    crate::state::TargetRef::Object(object) => !expected_group
                        .legal_targets
                        .contains(&Target::Object(*object)),
                    crate::state::TargetRef::Team(_) => true,
                })
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
        }
        if choices.divisions.iter().any(|division| {
            choices
                .target_groups
                .iter()
                .find(|group| group.occurrence == division.occurrence)
                .is_none_or(|group| usize::from(division.target_index) >= group.targets.len())
                || division.amount < CheckedI64::ZERO
        }) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        self.validate_announced_divisions(subject, choices)?;
        Ok(())
    }

    fn validate_announced_divisions(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Result<(), EngineFault> {
        if let Some((_, total, allow_empty)) = self.announced_division_contract(subject, choices)? {
            let at_most = self.divides_at_most(subject);
            validate_target_division(choices, total, allow_empty, at_most)
        } else if choices.divisions.is_empty() {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightChoices)
        }
    }

    fn divides_counted_total(&self, ability: &AbilityDefinition, choices: &StackChoices) -> bool {
        ability.traits.iter().any(|value| {
            matches!(
                value,
                vizier_content_magic::AbilityTrait::DistributesCountAmongTargets
                    | vizier_content_magic::AbilityTrait::DistributesUpToCountAmongTargets
            )
        }) || ability.mode_choice.is_some()
            && vizier_content_magic::divides_counted_total(
                self.pack.catalog(),
                &chosen_form(ability, choices),
            )
    }

    /// Check the shares on the stack without testing current target legality.
    /// Fixed and chosen-X totals survive the cast. A board count from the time
    /// of announcement does not, so only the slots and shares can be checked
    /// for such a count.
    pub(in crate::game) fn validate_retained_announcement(
        &self,
        object: vizier_core::ObjectId,
        spell: &crate::state::SpellState,
    ) -> Result<(), EngineFault> {
        let choices = &spell.choices;
        let subject = super::super::in_flight::InFlightSubject::ResolutionSpell(object);
        let ability = self.ability_for_subject(subject);
        if let Some(ability) = ability
            && (!super::super::madness::valid_branch(self, object, spell, ability)
                || !super::super::kicker_variable::valid_targets(ability, choices))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if let Some(ability) = ability
            && !ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::DistributesChosenXAmongTargets)
            && self.divides_counted_total(ability, choices)
        {
            return validate_target_division(choices, i64::MAX, true, true);
        }
        self.validate_announced_divisions(subject, choices)
    }

    /// Whether the shares of this ability need not add up to the number.
    pub(in crate::game) fn divides_at_most(
        &self,
        subject: super::super::in_flight::InFlightSubject,
    ) -> bool {
        self.ability_for_subject(subject).is_some_and(|ability| {
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::DistributesUpToCountAmongTargets)
        })
    }

    /// Shared choice metadata for announcement validation and authoring.
    pub(in crate::game) fn announced_division_contract(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Result<Option<(crate::state::TargetOccurrenceId, i64, bool)>, EngineFault> {
        let Some(ability) = self.ability_for_subject(subject) else {
            return Ok(None);
        };
        let (total, allow_empty) = if ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::DistributesChosenXAmongTargets)
        {
            let total = choices
                .variables
                .get(&crate::state::VariableId(0))
                .ok_or(EngineFault::InvalidInFlightChoices)?
                .get();
            (total, false)
        } else if self.divides_counted_total(ability, choices) {
            // The group offers at most as many targets as the counted
            // number, which is the number that is divided.
            let total = self
                .legal_target_groups_for_subject_with_choices(subject, choices)
                .iter()
                .find(|group| u64::from(group.id) == DIVIDED_TARGET_GROUP)
                .map(|group| i64::from(group.maximum))
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            (total, true)
        } else if let Some(amount) = vizier_content_magic::announced_division_total(
            self.pack.catalog(),
            &chosen_form(ability, choices),
        ) {
            let total = super::super::additional_cost::evaluate_number(&amount, choices)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            (total, true)
        } else {
            return Ok(None);
        };
        Ok(Some((
            crate::state::TargetOccurrenceId(DIVIDED_TARGET_GROUP),
            total,
            allow_empty,
        )))
    }

    pub(in crate::game) fn validate_in_flight_variables(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        caster: vizier_core::PlayerId,
        choices: &StackChoices,
    ) -> Result<(), EngineFault> {
        use super::super::in_flight::InFlightSubject as Subject;
        let choices =
            &*crate::game::additional_cost::counted::without_beside_x(self, subject, choices);
        if choices.offered.is_some()
            && matches!(subject, Subject::Cast(_) | Subject::CastBack(_))
            && !super::super::offered_cost::valid_cast_cost(self, caster, subject, choices)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if super::super::kicker_variable::counts_targets(self, subject)
            && (choices.times_kicked > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                || choices.second_kicker != crate::state::SecondKickerPayment::Unpaid)
        {
            return Err(EngineFault::InvalidInFlightVariables);
        }
        let variables_valid = self.cast_time_variable_matches(subject, caster, choices)?
            && match subject {
                Subject::Cast(_) | Subject::CastBack(_)
                    if super::super::casting_form::selected_cost(self, subject, choices)
                        .is_some() =>
                {
                    super::super::casting_form::valid_variables(self, subject, choices)
                        .unwrap_or(false)
                }
                Subject::Cast(_) | Subject::CastBack(_)
                    if choices.offered.is_some_and(|ability| {
                        super::super::combat_cost_grant::stated(&self.pack, ability).is_some()
                    }) =>
                {
                    super::super::combat_cost_grant::payment(self, caster, subject, choices, None)
                        .is_some()
                }
                Subject::Cast(object) if choices.web_slinging => {
                    super::super::web_slinging::cost(self, object).is_some_and(|cost| {
                        super::super::alternative_cost_variables::valid(self, cost, choices)
                    })
                }
                Subject::Cast(object)
                    if choices.prowl == crate::state::ProwlCost::Paid
                        || choices.surged.is_paid()
                        || choices.freerunning == crate::state::FreerunningCost::Paid =>
                {
                    super::super::alternative_cost_variables::conditional_valid(
                        self, object, caster, choices,
                    )
                }
                super::super::in_flight::InFlightSubject::Cast(object)
                    if choices.spectacle == crate::state::SpectacleCost::Paid =>
                {
                    super::super::spectacle::cost(self, object).is_some_and(|cost| {
                        super::super::alternative_cost_variables::valid(self, cost, choices)
                    })
                }
                Subject::Cast(object) if choices.blitzed == crate::state::BlitzCost::Paid => {
                    super::super::alternative_cost_variables::blitz_valid(self, object, choices)
                }
                Subject::Cast(object) if super::super::sneak::selected(self, object) => {
                    super::super::sneak::cost_id(self, object).is_some_and(|cost| {
                        super::super::alternative_cost_variables::valid(self, cost, choices)
                    })
                }
                Subject::Cast(object) if super::super::bestow::selected(self, object) => {
                    super::super::bestow::valid_variables(self, object, choices)
                }
                Subject::Cast(_)
                    if choices.times_kicked > 0
                        && super::super::kicker_variable::is_variable(self, subject) =>
                {
                    super::super::kicker_variable::valid(choices)
                }
                Subject::Cast(object) | Subject::CastBack(object) => {
                    self.card_definition(object).is_some_and(|definition| {
                        let back = matches!(subject, Subject::CastBack(_));
                        // The half or face that is cast has the cost (rules
                        // 709.3 and 715.3).
                        let face = self.selected_spell_face(object);
                        let variable_mana_cost = if back {
                            self.pack.cast_back_has_variable_mana_cost(definition)
                        } else {
                            super::super::madness_variable::has_variable_cost(self, object)
                                .unwrap_or_else(|| {
                                    face.is_some_and(|face| {
                                        self.pack.face_has_variable_mana_cost(face)
                                    })
                                })
                        };
                        if super::super::cascade::is_free_cast(self, object) {
                            choices.variables.is_empty()
                        } else if variable_mana_cost
                            && (self.owner(object).is_some_and(|owner| {
                                super::super::airbend::can_cast(self, object, owner)
                                    || (!back
                                        && super::super::flashback::fixed_price(
                                            self, object, owner, choices,
                                        ))
                            }) || super::super::play_grant::free_subject(self, subject))
                        {
                            choices.variables.len() == 1
                                && choices.variables.get(&crate::state::VariableId(0))
                                    == Some(&CheckedI64::ZERO)
                        } else if variable_mana_cost
                            || (choices.casualty_paid.is_paid()
                                && super::super::casualty_variable::is_variable(self, subject))
                            || self.ability_for_subject(subject).is_some_and(|ability| {
                                self.pack.ability_has_variable_additional_cost(ability)
                            })
                        {
                            choices.variables.len() == 1
                                && choices
                                    .variables
                                    .get(&crate::state::VariableId(0))
                                    .is_some_and(|value| *value >= CheckedI64::ZERO)
                                && if back {
                                    self.pack
                                        .locked_cast_back_mana_cost_with_variables(
                                            definition,
                                            &choices.variables,
                                        )
                                        .is_some()
                                } else if let Some(cost) = self.owner(object).and_then(|owner| {
                                    super::super::madness::cost_id(self, object, owner).or_else(
                                        || super::super::miracle::cost_id(self, object, owner),
                                    )
                                }) {
                                    self.pack
                                        .locked_cost_payment_options(cost, &choices.variables)
                                        .is_some()
                                } else {
                                    face.is_some_and(|face| {
                                        self.pack
                                            .locked_face_cost_payment_options(
                                                face,
                                                &choices.variables,
                                            )
                                            .is_some()
                                    })
                                }
                        } else {
                            choices.variables.is_empty()
                        }
                    })
                }
                super::super::in_flight::InFlightSubject::ActivatedAbility(activation) => {
                    self.activation_variables_valid(activation, choices)
                }
                super::super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                    super::super::resolution_payment_stage::valid_variables(self, object, choices)
                }
                Subject::ResolutionSpell(object) => {
                    self.in_flight.as_ref().is_some_and(|_| {
                        super::super::combat_target_payment::valid_payment_choices(
                            self, object, choices,
                        ) || super::super::destruction_payment::valid_payment_choices(
                            self, object, choices,
                        )
                    }) || self.resolution_effect_variable(object).is_ok_and(|value| {
                        value.is_some_and(|expected| {
                            choices.variables.len() <= 1
                                && choices
                                    .variables
                                    .get(&expected.id)
                                    .is_none_or(|value| expected.contains(*value))
                        })
                    }) || choices.variables.is_empty()
                }
                Subject::SpecialAction(_)
                | Subject::PlayLand(_)
                | Subject::TurnUntap(_)
                | Subject::CombatDamage
                | Subject::CombatDamageAssignment
                | Subject::CombatDeclaration
                | Subject::TriggerPlacement(_)
                | Subject::TurnBoundary
                | Subject::ReturnEntry(_)
                | Subject::OpeningHand => choices.variables.is_empty(),
            };
        if !variables_valid {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }

    fn cast_time_variable_matches(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        caster: vizier_core::PlayerId,
        choices: &StackChoices,
    ) -> Result<bool, EngineFault> {
        if !matches!(
            subject,
            super::super::in_flight::InFlightSubject::Cast(_)
                | super::super::in_flight::InFlightSubject::CastBack(_)
        ) || !self
            .ability_for_subject(subject)
            .is_some_and(super::super::variable::graveyard_defined_x)
        {
            return Ok(true);
        }
        let allowed = self.opponent_graveyard_x_values(caster)?;
        Ok(choices
            .variables
            .get(&crate::state::VariableId(0))
            .is_some_and(|value| allowed.binary_search(value).is_ok()))
    }

    pub(in crate::game) fn validate_in_flight_modes(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Result<(), EngineFault> {
        if matches!(subject, super::super::in_flight::InFlightSubject::Cast(_))
            && super::super::mutate::definition(self.rules_query(), subject.object()).is_some()
            && matches!(choices.modes.as_slice(), [crate::state::ModeId(1 | 2)])
        {
            return Ok(());
        }
        let mode_choice = self.ability_for_subject(subject).and_then(|ability| {
            if matches!(
                subject,
                super::super::in_flight::InFlightSubject::ResolutionAbility(_)
                    | super::super::in_flight::InFlightSubject::ResolutionSpell(_)
            ) {
                ability.mode_choice.as_deref()
            } else {
                ability.announcement_mode_choice()
            }
        });
        let modes = if let super::super::in_flight::InFlightSubject::Cast(object) = subject
            && (super::super::bestow::cost_id(self, object).is_some()
                || self
                    .card_definition(object)
                    .and_then(|id| super::super::adventure_layout::spell_face(&self.pack, id))
                    .is_some())
            && matches!(choices.modes.first(), Some(crate::state::ModeId(1 | 2)))
        {
            &choices.modes[1..]
        } else {
            &choices.modes
        };
        if let super::super::in_flight::InFlightSubject::ResolutionAbility(object) = subject
            && mode_choice.is_some_and(|choice| choice.maximum_condition.is_some())
            && let Some(ability) = self.rules_query().resolution_ability(object)
            && !super::super::commander_modes::valid_paid_modes(
                mode_choice,
                &ability.captured,
                modes,
            )
        {
            return Err(EngineFault::InvalidInFlightModes);
        }
        let valid = super::super::decision_modes::valid_choice(mode_choice, modes)
            && super::super::casting_branch::elects_its_modes(self, subject, choices);
        valid.then_some(()).ok_or(EngineFault::InvalidInFlightModes)
    }
}
