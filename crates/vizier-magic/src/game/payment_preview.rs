//! Immediate costs of a staged payment, without answering its host decision.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::command::BoundaryPlan;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{MagicEngine, SimulationError};
use crate::state::{MagicEventKind, MagicState, ManaUnit, ObjectReference, RuleTag, RulesSource};

pub(super) struct PaymentCostPreview {
    pub state: MagicState,
    pub available: Vec<ManaUnit>,
    pub kept: Vec<ManaUnit>,
    pub remaining: Vec<crate::VisibleManaRequirement>,
    pub additional_costs_complete: bool,
    bounded_work_used: Option<u32>,
    spent: Option<crate::state::PaymentRecord>,
}

impl MagicEngine {
    /// Reuse the production source, replacement and reducer owners. This
    /// preview does not spend the subject's mana cost, create its stack object,
    /// pass priority, resolve triggers or run state-based actions.
    pub(super) fn preview_payment_costs(&self) -> Result<PaymentCostPreview, SimulationError> {
        self.preview_payment_costs_with_spend(None)
    }

    /// These production resolution owners price only mana. Their later
    /// continuations may require hidden regions that payment does not.
    pub(super) fn has_mana_only_resolution_payment(&self) -> bool {
        self.in_flight.as_ref().is_some_and(|cursor| {
            let InFlightStage::Payment(choices) = &cursor.stage else {
                return false;
            };
            // The general payment request ends at its cost. The instructions
            // that read the answer follow.
            if super::resolution_evaluation::mana_payment::current(self).is_some_and(|request| {
                request.player == cursor.decision_player
                    && matches!(
                        request.settlement,
                        crate::state::ManaPaymentSettlement::Answer(_)
                    )
            }) {
                return true;
            }
            let payer_matches_combat_cost = |object| {
                super::combat_target_payment::current_payment(self, object)
                    .is_some_and(|payment| payment.player == cursor.decision_player)
            };
            match cursor.subject {
                InFlightSubject::ResolutionSpell(object) => {
                    super::counter_unless_paid::current(self, object).is_some_and(|payment| {
                        !payment.pays_life() && payment.player == cursor.decision_player
                    }) || super::resolution_staged_spell::requirements(self, object).is_some()
                        || super::repeated_graveyard_choice::current_payment_choices(self, object)
                            .is_some()
                        || super::destruction_payment::current_payment(self, object)
                            .is_some_and(|payment| payment.player == cursor.decision_player)
                        || payer_matches_combat_cost(object)
                }
                InFlightSubject::ResolutionAbility(object) => {
                    super::resolution_payment_stage::mana_only_payer_matches(
                        self,
                        object,
                        cursor.decision_player,
                        choices,
                    ) || super::resolution_permanent_selection::payment_payer_matches(
                        self.rules_query(),
                        object,
                        cursor.decision_player,
                        choices,
                    ) || super::triggers::each_player_damage_payment::current_payer(
                        self, object, choices,
                    ) == Some(cursor.decision_player)
                        || super::triggers::destroy_unless_paid::current_payer(self, object)
                            == Some(cursor.decision_player)
                        || payer_matches_combat_cost(object)
                        || super::counter_unless_paid::current_resolution_ability(self, object)
                            .is_some_and(|payment| {
                                !payment.pays_life() && payment.player == cursor.decision_player
                            })
                }
                InFlightSubject::Cast(_)
                | InFlightSubject::CastBack(_)
                | InFlightSubject::ActivatedAbility(_)
                | InFlightSubject::SpecialAction(_)
                | InFlightSubject::PlayLand(_)
                | InFlightSubject::TurnUntap(_)
                | InFlightSubject::CombatDamage
                | InFlightSubject::CombatDamageAssignment
                | InFlightSubject::CombatDeclaration
                | InFlightSubject::ReturnEntry(_)
                | InFlightSubject::TurnBoundary
                | InFlightSubject::TriggerPlacement(_)
                | InFlightSubject::OpeningHand => false,
            }
        })
    }

    pub(super) fn preview_paid_resolution_mana_costs(
        &self,
        maximum_entries: u32,
    ) -> Result<(MagicState, u32, crate::state::PaymentRecord), SimulationError> {
        if !self.has_mana_only_resolution_payment() {
            return Err(SimulationError::InvalidAction);
        }
        let preview = self.preview_payment_costs_with_spend(Some(maximum_entries))?;
        if !preview.additional_costs_complete || !preview.remaining.is_empty() {
            return Err(SimulationError::InvalidAction);
        }
        Ok((
            preview.state,
            preview
                .bounded_work_used
                .ok_or(SimulationError::InvalidAction)?,
            preview.spent.ok_or(SimulationError::InvalidAction)?,
        ))
    }

    fn preview_payment_costs_with_spend(
        &self,
        maximum_entries: Option<u32>,
    ) -> Result<PaymentCostPreview, SimulationError> {
        let cursor = self
            .in_flight
            .as_ref()
            .ok_or(SimulationError::InvalidAction)?;
        let InFlightStage::Payment(choices) = &cursor.stage else {
            return Err(SimulationError::InvalidAction);
        };
        let player = cursor.decision_player;
        for activation in &cursor.activated_mana_abilities {
            self.checked_mana_units_with_triggered_mana_choices(player, *activation, None)
                .map_err(SimulationError::RulesFault)?;
        }
        let floating = self
            .chosen_floating(Some(cursor), player)
            .ok_or(SimulationError::InvalidAction)?;
        let mut available = floating.chosen;
        let mut costs = self
            .source_activation_plan_for_subject(
                player,
                cursor.subject,
                &cursor.activated_mana_abilities,
                &cursor.activated_special_mana,
                Some(&cursor.source_mana_rewards),
                &mut available,
            )
            .map_err(|_| SimulationError::InvalidAction)?;
        super::payment::delve::settle(self, cursor.meta, player, cursor.subject, &mut costs)
            .map_err(|_| SimulationError::InvalidAction)?;
        let cost_waits_for_mana = super::web_slinging::waiting_for_tap(self, choices)
            || super::additional_cost::untap::pending_waits_for_mana(self);
        let additional_costs_complete = !cost_waits_for_mana
            && self.additional_costs_satisfied(player, cursor.subject, choices);
        // Object costs are not all sacrifices: production also offers discard,
        // exile, return and tap costs here. Never infer a move from its UI label.
        if !cost_waits_for_mana {
            let extra = self
                .additional_cost_prefix_plan(
                    player,
                    cursor.subject,
                    choices,
                    costs.zone_change_batches.iter().map(Vec::len).sum(),
                    &costs.mutations,
                )
                .ok_or(SimulationError::InvalidAction)?;
            if !extra.random_discards.is_empty() {
                return Err(SimulationError::IncompleteKnowledge);
            }
            super::additional_cost::hand::append(self, player, cursor.subject, &mut costs)
                .map_err(SimulationError::RulesFault)?;
            costs.mutations.extend(extra.mutations);
            costs.zone_change_batches.extend(extra.zone_change_batches);
            super::additional_cost::library_top::append(self, player, cursor.subject, &mut costs)
                .map_err(SimulationError::RulesFault)?;
        }
        let (_, remaining) = self
            .pending_payment_requirements()
            .ok_or(SimulationError::InvalidAction)?;
        let (after, spent) = if maximum_entries.is_some() {
            let alternatives =
                super::payment_requirement::alternatives_for_subject(self, cursor.subject, choices)
                    .ok_or(SimulationError::InvalidAction)?;
            let payment = self
                .spend_payment_alternatives(
                    cursor,
                    &cursor.activated_mana_abilities,
                    &available,
                    &alternatives,
                )
                .ok_or(SimulationError::InvalidAction)?;
            (payment.remaining, Some(payment.record))
        } else {
            (available.clone(), None)
        };
        costs.mutations.push(MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player,
            before: self
                .player(player)
                .ok_or(SimulationError::InvalidAction)?
                .mana
                .clone(),
            after: floating.kept.iter().cloned().chain(after).collect(),
        });
        let source = match cursor.subject {
            InFlightSubject::Cast(object)
            | InFlightSubject::ResolutionAbility(object)
            | InFlightSubject::ResolutionSpell(object) => {
                RulesSource::Object(ObjectReference::Live(object))
            }
            InFlightSubject::ActivatedAbility(activation) => {
                RulesSource::Object(ObjectReference::Live(activation.source))
            }
            InFlightSubject::SpecialAction(effect) => self
                .rules_query()
                .effect(effect)
                .ok_or(SimulationError::InvalidAction)?
                .source
                .clone(),
            InFlightSubject::CombatDeclaration => RulesSource::Rule(RuleTag(33)),
            InFlightSubject::CastBack(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => return Err(SimulationError::InvalidAction),
        };
        let plan = BoundaryPlan {
            payment_prefix: costs.take_payment_prefix(),
            before: costs.mutations,
            before_zone_change_batches: costs.zone_change_batches,
            mana_activations: costs.mana_activations,
            ..BoundaryPlan::default()
        };
        let plan = match super::mana_damage::prepare(self, cursor.meta, &source, plan)
            .map_err(SimulationError::RulesFault)?
        {
            super::mana_damage::Plan::Complete(plan) => *plan,
            super::mana_damage::Plan::Choice(_, _) => return Err(SimulationError::InvalidAction),
        };
        let (state, bounded_work_used) = if let Some(maximum_entries) = maximum_entries {
            let (state, work_used) = self
                .preview_bounded_boundary_prefix(
                    cursor.meta,
                    source,
                    plan,
                    maximum_entries as usize,
                )
                .map_err(SimulationError::RulesFault)?
                .ok_or(SimulationError::WorkBudget)?;
            (
                state,
                Some(u32::try_from(work_used).map_err(|_| SimulationError::WorkBudget)?),
            )
        } else {
            (
                self.preview_boundary_prefix(cursor.meta, source, plan)
                    .map_err(SimulationError::RulesFault)?,
                None,
            )
        };
        Ok(PaymentCostPreview {
            state,
            available,
            kept: floating.kept,
            remaining: remaining
                .iter()
                .map(super::projection::project_requirement)
                .collect(),
            additional_costs_complete,
            bounded_work_used,
            spent,
        })
    }
}
