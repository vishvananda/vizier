use vizier_content_magic::{AbilityDefinition, ActivationTiming, ActivationTracking, TriggerStep};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use crate::state::{ObjectReference, PhaseKind, StepKind, TurnMachineState, ZoneKind};

#[path = "activation_condition_attached.rs"]
mod attached_condition;
#[path = "activation_condition_count.rs"]
pub(super) mod counted_condition;

impl MagicEngine {
    pub(super) fn activation_limits_hold(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
    ) -> bool {
        self.activation_limits_hold_with_count(player, selected, ability, true)
    }

    pub(super) fn activation_limits_hold_with_count(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
        check_count: bool,
    ) -> bool {
        let source = selected.source;
        if !super::room::unlock_available(self, source, ability) {
            return false;
        }
        let Some(activation) = &ability.activation else {
            return false;
        };
        if activation.loyalty_cost.is_some()
            && (!self.sorcery_timing(player)
                || !super::loyalty_activation::allowed(self, source, ability))
        {
            return false;
        }
        let timing_holds = match activation.timing {
            ActivationTiming::Any => true,
            ActivationTiming::Step {
                step,
                on_activators_turn,
            } => step_window_holds(&self.active_flow().turn, player, step, on_activators_turn),
            ActivationTiming::ControllerTurn => self.active_player() == Some(player),
            ActivationTiming::Sorcery => self.sorcery_timing(player),
            ActivationTiming::BeforeAttackers => self.before_attackers_window(),
            ActivationTiming::OpponentTurnBeforeAttackers => {
                self.opponent_turn_before_attackers(player)
            }
            ActivationTiming::Combat => {
                self.active_flow().turn.phase == PhaseKind::Combat
                    && self.active_flow().combat.is_some()
            }
            ActivationTiming::ContinuouslyControlledSinceTurnStart => {
                self.continuously_controlled_since_turn_start(source, player)
            }
        };
        let (activation_count, granted_limit) = if activation.tracking == ActivationTracking::None {
            (0, 1)
        } else if let Some(origin) =
            super::activation::graveyard_activation_origin(self, selected, ability)
        {
            let origin = crate::state::RulesSource::Object(origin);
            let count = self
                .state
                .active_object(source)
                .into_iter()
                .flat_map(|object| &object.designations)
                .filter(|record| {
                    record.kind == super::activation::GRAVEYARD_ACTIVATION_MARKER
                        && record.source == origin
                        && record.value == crate::state::TypedValue::AbilityDefinition(ability.id)
                        && self.rules_query().duration_active(&record.duration)
                })
                .count();
            (u32::try_from(count).unwrap_or(u32::MAX), 1)
        } else {
            (
                self.rules_query().tracked_activation_count(
                    &ObjectReference::Live(source),
                    ability.id,
                    activation.tracking.tracks_object_lifetime(),
                ),
                self.granted_activation_limit(source, ability.id),
            )
        };
        let tracking_holds = match activation.tracking {
            ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) => self
                .rules_query()
                .controlled_snow_basic_land_count(player, land_type)
                .is_ok_and(|count| {
                    i64::from(activation_count) < count.saturating_mul(i64::from(granted_limit))
                }),
            tracking => activation_tracking_holds(tracking, activation_count, granted_limit),
        };
        timing_holds
            && activation.conditions.iter().all(|condition| {
                let value = match condition.value {
                vizier_content_magic::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) => {
                    i64::try_from(
                        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                            .iter()
                            .filter(|object| {
                                self.rules_query()
                                    .current_characteristics_shared(**object)
                                    .is_ok_and(|current| {
                                        current.type_line.subtypes.contains(&subtype)
                                    })
                            })
                            .count(),
                    )
                    .ok()
                }
                vizier_content_magic::ActivationConditionValue::SourceClassLevel => self
                    .state
                    .active_object(source)
                    .map(|object| i64::from(crate::state::class_level::level(object))),
                vizier_content_magic::ActivationConditionValue::ActivatorHandSize => i64::try_from(
                    self.objects_in(self.location(ZoneKind::Hand, Some(player)))
                        .len(),
                )
                .ok(),
                vizier_content_magic::ActivationConditionValue::ActivatorControlsCreatureWithFlying => {
                    super::activation_condition_flying::controlled_flying_creature_count(
                        self.rules_query(),
                        player,
                    )
                    .ok()
                }
                vizier_content_magic::ActivationConditionValue::ActivatorCreatureTotalPower => {
                    super::activation_condition_total_power::total(self.rules_query(), player).ok()
                }
                vizier_content_magic::ActivationConditionValue::ActivatorDistinctCreaturePowerCount => {
                    super::activation_condition_distinct_power::controlled_distinct_power_count(
                        self.rules_query(),
                        player,
                    )
                    .ok()
                }
                vizier_content_magic::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(
                    threshold,
                ) => super::creature_power::count(self.rules_query(), player, threshold).ok(),
                vizier_content_magic::ActivationConditionValue::CreatureCardsAboveSource => {
                    self.creature_cards_above_source(source)
                }
                vizier_content_magic::ActivationConditionValue::SourceAttackedThisTurn => {
                    use super::evaluator::RuntimeQueries;
                    self.rules_query()
                        .object_attacked_this_turn(&ObjectReference::Live(source))
                        .map(i64::from)
                }
                vizier_content_magic::ActivationConditionValue::SourceIsBlocked => {
                    Some(self.active_flow().combat.as_ref().map_or(0, |combat| {
                        i64::from(
                            combat
                                .blockers
                                .iter()
                                .any(|blocker| blocker.attackers.contains(&source)),
                        )
                    }))
                }
                vizier_content_magic::ActivationConditionValue::SourceCounterCount(counter) => {
                    let kind = super::source_counter::kind_id(counter);
                    self.state.active_object(source).map(|object| {
                        object
                            .counters
                            .get(&kind)
                            .copied()
                            .unwrap_or(crate::state::GameInt::ZERO)
                            .get()
                    })
                }
                vizier_content_magic::ActivationConditionValue::ActivatorControlsSnowLand => {
                    self.rules_query().controlled_snow_land_count(player).ok()
                }
                vizier_content_magic::ActivationConditionValue::ActivatorControlsSnowMountain => {
                    super::trigger_effect::controlled_snow_mountain_count(
                        self.rules_query(),
                        player,
                    )
                    .ok()
                }
                vizier_content_magic::ActivationConditionValue::DefendingPlayerControlsSnowLand => self
                    .active_flow()
                    .combat
                    .as_ref()
                    .and_then(|combat| combat.defending_players.first().copied())
                    .and_then(|defender| {
                        self.rules_query().controlled_snow_land_count(defender).ok()
                    }),
                vizier_content_magic::ActivationConditionValue::ActivatorHasCitysBlessing => {
                    Some(i64::from(crate::state::citys_blessing::has_blessing(
                        &self.state, self.state.active_game_id(), player,
                    )))
                }
                vizier_content_magic::ActivationConditionValue::AttachedObjectIsWhite => {
                    attached_condition::attached_object_is_white(self, source)
                }
                vizier_content_magic::ActivationConditionValue::ActivatorObjectCount(selector) => {
                    if check_count {
                        counted_condition::bounded(
                            self.rules_query(),
                            player,
                            selector,
                            condition.operand.max(1),
                        )
                        .ok()
                    } else {
                        return true;
                    }
                }
            };
                value.is_some_and(|value| condition.comparison.holds(value, condition.operand))
            })
            && tracking_holds
    }

    fn granted_activation_limit(
        &self,
        source: ObjectId,
        ability: vizier_content_magic::AbilityDefId,
    ) -> u32 {
        // Each continuous effect grants a separate instance of the ability.
        // Its definition is shared, but each instance permits one activation.
        let query = self.rules_query();
        let grants = query
            .effects()
            .filter(|(_, effect)| {
                if !query.duration_active(&effect.duration) {
                    return false;
                }
                let crate::state::EffectKind::Continuous(continuous) = &effect.kind else {
                    return false;
                };
                continuous.parts.iter().any(|part| {
                    (part.operation == super::command::GRANTED_ABILITY_EFFECT
                        || part.operation == super::command::GRANTED_ABILITY_INSTANCE_EFFECT)
                        && effect.captured.get(
                            usize::from(part.capture_range.start)
                                ..usize::from(part.capture_range.end),
                        ) == Some(
                            &[
                                crate::state::TypedValue::Object(ObjectReference::Live(source)),
                                crate::state::TypedValue::AbilityDefinition(ability),
                            ][..],
                        )
                })
            })
            .count();
        let characteristic_instances = self.current_characteristics(source).map_or(0, |current| {
            current
                .abilities
                .iter()
                .filter(|id| **id == ability)
                .count()
        });
        u32::try_from(grants.max(characteristic_instances))
            .unwrap_or(u32::MAX)
            .max(1)
    }

    fn creature_cards_above_source(&self, source: ObjectId) -> Option<i64> {
        let object = self.state.objects().get(source)?;
        let creature = self.pack.creature_type()?;
        let objects = self.objects_in(object.location);
        let position = objects.iter().position(|candidate| *candidate == source)?;
        objects[position + 1..]
            .iter()
            .filter(|candidate| {
                self.current_characteristics(**candidate)
                    .is_ok_and(|current| current.type_line.card_types.contains(&creature))
            })
            .count()
            .try_into()
            .ok()
    }
}

/// Each granted instance of an ability carries its own activation allowance, so
/// the limit accounts for the number of live grants.
pub(super) const fn activation_tracking_holds(
    tracking: ActivationTracking,
    activation_count: u32,
    granted_instances: u32,
) -> bool {
    match tracking {
        ActivationTracking::None | ActivationTracking::ThisAbilityThisTurn => true,
        ActivationTracking::PowerUp => activation_count == 0,
        ActivationTracking::Exhaust
        | ActivationTracking::OncePerObject
        | ActivationTracking::OnceEachTurn => activation_count < granted_instances,
        ActivationTracking::AtMostEachTurn(limit) => {
            activation_count < limit.saturating_mul(granted_instances)
        }
        ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(_) => false,
    }
}

pub(super) fn step_window_holds(
    turn: &TurnMachineState,
    activator: PlayerId,
    step: TriggerStep,
    on_activators_turn: bool,
) -> bool {
    let (phase, step) = content_step(step);
    (!on_activators_turn || turn.player.active() == Some(activator))
        && turn.phase == phase
        && turn.step == step
}

pub(super) const fn content_step(step: TriggerStep) -> (PhaseKind, Option<StepKind>) {
    match step {
        TriggerStep::Upkeep => (PhaseKind::Beginning, Some(StepKind::Upkeep)),
        TriggerStep::Draw => (PhaseKind::Beginning, Some(StepKind::Draw)),
        TriggerStep::BeginningOfCombat => (PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
        TriggerStep::DeclareBlockers => (PhaseKind::Combat, Some(StepKind::DeclareBlockers)),
        TriggerStep::EndOfCombat => (PhaseKind::Combat, Some(StepKind::EndOfCombat)),
        TriggerStep::FirstMainPhase => (PhaseKind::PrecombatMain, None),
        TriggerStep::SecondMainPhase => (PhaseKind::PostcombatMain, None),
        TriggerStep::Cleanup => (PhaseKind::Ending, Some(StepKind::Cleanup)),
        TriggerStep::End => (PhaseKind::Ending, Some(StepKind::End)),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PhaseKind, PlayerId, StepKind, TriggerStep, TurnMachineState, activation_tracking_holds,
        step_window_holds,
    };
    use crate::state::{Timestamp, TurnId};
    use std::collections::{BTreeSet, VecDeque};
    use vizier_content_magic::ActivationTracking;

    #[test]
    fn step_windows_use_the_activator_and_require_the_matching_phase_and_step() {
        crate::game::survival_tests::second_main_boundary_observes_only_tapped_current_controller_sources();
        crate::game::boast_tests::boast_history_expires_and_reentry_is_a_new_source();
        crate::game::boast_tests::boast_tracks_attacking_incarnation_and_each_ability_through_checkpoint();
        for (step, phase, runtime_step) in [
            (TriggerStep::Upkeep, PhaseKind::Beginning, StepKind::Upkeep),
            (TriggerStep::Draw, PhaseKind::Beginning, StepKind::Draw),
            (
                TriggerStep::BeginningOfCombat,
                PhaseKind::Combat,
                StepKind::BeginningOfCombat,
            ),
            (
                TriggerStep::DeclareBlockers,
                PhaseKind::Combat,
                StepKind::DeclareBlockers,
            ),
            (
                TriggerStep::EndOfCombat,
                PhaseKind::Combat,
                StepKind::EndOfCombat,
            ),
            (TriggerStep::End, PhaseKind::Ending, StepKind::End),
        ] {
            let mut turn = TurnMachineState {
                turn: TurnId(1),
                ordinal: 1,
                started_at: Timestamp(1),
                player_turn_starts: std::collections::BTreeMap::from([(PlayerId(1), Timestamp(1))])
                    .into(),
                player_upkeep_starts: std::sync::Arc::default(),
                previous_player_upkeep_starts: std::sync::Arc::default(),
                player: crate::state::TurnPlayer::Active(PlayerId(1)),
                normal_turn_player: PlayerId(1),
                phase,
                step: Some(runtime_step),
                step_ordinal: 1,
                cleanup_iteration: 0,
                upcoming_turns: VecDeque::new(),
                skipped: BTreeSet::new(),
                extra_phases: VecDeque::new(),
            };
            for scoped in [false, true] {
                assert!(step_window_holds(&turn, PlayerId(1), step, scoped));
                assert_eq!(step_window_holds(&turn, PlayerId(2), step, scoped), !scoped);
                turn.phase = PhaseKind::PrecombatMain;
                assert!(!step_window_holds(&turn, PlayerId(1), step, scoped));
                turn.phase = phase;
                turn.step = Some(StepKind::Cleanup);
                assert!(!step_window_holds(&turn, PlayerId(1), step, scoped));
                turn.step = None;
                assert!(!step_window_holds(&turn, PlayerId(1), step, scoped));
                turn.step = Some(runtime_step);
            }
        }
        assert!(activation_tracking_holds(ActivationTracking::None, 99, 1));
        assert!(activation_tracking_holds(
            ActivationTracking::ThisAbilityThisTurn,
            99,
            1
        ));
        assert!(activation_tracking_holds(
            ActivationTracking::OnceEachTurn,
            0,
            1
        ));
        assert!(!activation_tracking_holds(
            ActivationTracking::OnceEachTurn,
            1,
            1
        ));
        assert!(activation_tracking_holds(
            ActivationTracking::AtMostEachTurn(3),
            0,
            1
        ));
        assert!(activation_tracking_holds(
            ActivationTracking::AtMostEachTurn(3),
            2,
            1
        ));
        assert!(!activation_tracking_holds(
            ActivationTracking::AtMostEachTurn(3),
            3,
            1
        ));
        // A second live grant of the same ability carries its own allowance.
        assert!(activation_tracking_holds(
            ActivationTracking::OnceEachTurn,
            1,
            2
        ));
        assert!(activation_tracking_holds(
            ActivationTracking::AtMostEachTurn(3),
            5,
            2
        ));
        assert!(!activation_tracking_holds(
            ActivationTracking::AtMostEachTurn(3),
            6,
            2
        ));
    }
}
