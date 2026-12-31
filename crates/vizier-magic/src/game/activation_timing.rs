use vizier_content_magic::{
    AbilityDefinition, AbilityTrait, ActivationTiming, ActivationTracking, TriggerStep,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ActivationAllowance;

use super::MagicEngine;
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use crate::state::{
    ObjectReference, PhaseKind, ScheduledPart, StepKind, TurnMachineState, ZoneKind,
};

#[path = "activation_condition_attached.rs"]
mod attached_condition;
#[path = "activation_condition_count.rs"]
pub(super) mod counted_condition;

/// Which activation conditions a legality check asks. Timing and tracking are
/// asked every time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConditionCheck {
    /// The player is about to begin the activation (rule 602.5b).
    Now,
    /// A payment prefix asks counts and condition programs when it reaches the
    /// source.
    Deferred,
    /// The activation has begun. Paying its costs can make a condition false
    /// without making the activation illegal (rules 602.2b and 602.5b).
    Announced,
}

impl MagicEngine {
    #[cfg(test)]
    pub(super) fn activation_limits_hold(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
    ) -> bool {
        self.activation_limits_hold_at(player, selected, ability, ConditionCheck::Now)
    }

    pub(super) fn activation_limits_hold_with_count(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
        check_count: bool,
    ) -> bool {
        let check = if check_count {
            ConditionCheck::Now
        } else {
            ConditionCheck::Deferred
        };
        self.activation_limits_hold_at(player, selected, ability, check)
    }

    pub(super) fn activation_limits_hold_at(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
        check: ConditionCheck,
    ) -> bool {
        let check_count = check != ConditionCheck::Deferred;
        let source = selected.source;
        if !super::room::unlock_available(self, source, ability)
            || !super::reconfigure::can_unattach(self, source, ability)
        {
            return false;
        }
        let Some(activation) = &ability.activation else {
            return false;
        };
        let instant = self.lifts_sorcery_timing(player, source, ability);
        if activation.loyalty_cost.is_some()
            && (!(instant || self.sorcery_timing(player))
                || !super::loyalty_activation::allowed(self, player, selected, ability))
        {
            return false;
        }
        let timing_holds = (instant && activation.timing == ActivationTiming::Sorcery)
            || self.activation_window_holds(player, source, activation.timing);
        let tracking_holds = self.activation_uses_remain(player, selected, ability);
        let conditions: &[_] = if check == ConditionCheck::Announced {
            &[]
        } else {
            &activation.conditions
        };
        timing_holds
            && conditions.iter().all(|condition| {
                let value = match condition.value {
                vizier_content_magic::ActivationConditionValue::AbilityConditionProgram => {
                    // As for counted conditions, a payment prefix asks this
                    // of a source that it has not yet reached.
                    if check_count {
                        ability_condition_holds(self.rules_query(), ability, source, player)
                            .map(i64::from)
                    } else {
                        return true;
                    }
                }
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
                vizier_content_magic::ActivationConditionValue::SourcePower => {
                    self.rules_query().current_characteristics_shared(source).ok()
                        .and_then(|current| current.power.map(crate::state::GameInt::get))
                }
                vizier_content_magic::ActivationConditionValue::SourceIsAttacking => {
                    use super::evaluator::RuntimeQueries;
                    self.rules_query().object_is_attacking(&ObjectReference::Live(source)).map(i64::from)
                }
                vizier_content_magic::ActivationConditionValue::CreaturesDiedThisTurn => {
                    use super::evaluator::RuntimeQueries;
                    self.rules_query().creatures_died_this_turn()
                }
                vizier_content_magic::ActivationConditionValue::ActivatorAttackedThisTurn => {
                    use super::evaluator::RuntimeQueries;
                    self.rules_query().player_attacked_this_turn(player).map(i64::from)
                }
                vizier_content_magic::ActivationConditionValue::ActivatorSpellsCastThisTurn(qualifier) => {
                    use super::evaluator::RuntimeQueries;
                    self.rules_query().player_spells_cast_this_turn(player, qualifier)
                }
                vizier_content_magic::ActivationConditionValue::ActivatorGraveyardCardTypes => {
                    self.rules_query().player_graveyard_types(player, Some(condition.operand))
                }
                vizier_content_magic::ActivationConditionValue::MaximumOpponentPoison => {
                    // Only a positive inclusive minimum is valid for this
                    // condition. Test it independently for each opponent.
                    return self.rules_query().count_matching_opponents(player, |opponent| {
                        opponent.counters.get(&super::POISON_COUNTER)
                            .is_some_and(|count| count.get() >= condition.operand)
                    }).is_some_and(|qualifying| qualifying > 0);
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
                            source,
                            ability.id,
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

    /// Whether `player` can pay a tap or untap symbol in the cost of an
    /// ability of this creature (rules 302.6 and 602.5a): the player has
    /// controlled it since their turn began, it has haste, or a rule lets the
    /// player act as though it had haste. Every reader of that question asks
    /// here. A caller that asks for many creatures gives the live rules it
    /// read once; otherwise they are read only for a creature that needs
    /// them.
    pub(in crate::game) fn symbol_costs_ready(
        &self,
        creature: ObjectId,
        player: PlayerId,
        rules: Option<&[LiveStaticRestriction]>,
    ) -> bool {
        let lifted = ActivationAllowance::AsThoughHaste;
        self.continuously_controlled_since_controllers_turn(creature, player)
            || self.object_has_keyword(creature, "Haste")
            || rules.map_or_else(
                || self.activation_limit_lifted(player, creature, lifted),
                |rules| self.activation_limit_lifted_under(rules, player, creature, lifted),
            )
    }

    /// Whether a rule lets `player` activate this loyalty or equip ability
    /// now, where only the time of a sorcery would. The rules are read only
    /// outside that time and only for these abilities.
    fn lifts_sorcery_timing(
        &self,
        player: PlayerId,
        source: ObjectId,
        ability: &AbilityDefinition,
    ) -> bool {
        let Some(activation) = &ability.activation else {
            return false;
        };
        let allowance = if activation.loyalty_cost.is_some() {
            ActivationAllowance::InstantLoyalty
        } else if ability.traits.contains(&AbilityTrait::Equip) {
            ActivationAllowance::InstantEquip
        } else {
            return false;
        };
        !self.sorcery_timing(player) && self.activation_limit_lifted(player, source, allowance)
    }

    /// Whether the printed time to activate is now (rule 602.5).
    fn activation_window_holds(
        &self,
        player: PlayerId,
        source: ObjectId,
        timing: ActivationTiming,
    ) -> bool {
        match timing {
            // Only the activation of a player with priority asks this of
            // such an ability; no payment includes it.
            ActivationTiming::Any | ActivationTiming::Instant => true,
            ActivationTiming::Step {
                step,
                on_activators_turn,
            } => step_window_holds(&self.active_flow().turn, player, step, on_activators_turn),
            ActivationTiming::ControllerTurn => self.active_player() == Some(player),
            ActivationTiming::Sorcery => self.sorcery_timing(player),
            ActivationTiming::BeforeAttackers => self.before_attackers_window(),
            ActivationTiming::ActivatorTurnBeforeAttackers => {
                self.active_player() == Some(player) && self.before_attackers_window()
            }
            ActivationTiming::OpponentTurnBeforeAttackers => {
                self.opponent_turn_before_attackers(player)
            }
            ActivationTiming::Combat => {
                self.active_flow().turn.phase == PhaseKind::Combat
                    && self.active_flow().combat.is_some()
            }
            ActivationTiming::ContinuouslyControlledSinceTurnStart => {
                self.continuously_controlled_since_controllers_turn(source, player)
            }
        }
    }

    /// Whether the limit on uses allows one more activation.
    fn activation_uses_remain(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
        ability: &AbilityDefinition,
    ) -> bool {
        let Some(activation) = &ability.activation else {
            return false;
        };
        if activation.tracking == ActivationTracking::None && activation.loyalty_cost.is_none() {
            return true;
        }
        let source = selected.source;
        let granted = super::activation::activation_grant(self, selected, ability);
        // With two loyalty activations each turn, the same ability can be
        // both. The permanent's shared limit counts them (rule 606.3).
        if activation.loyalty_cost.is_some()
            && granted.is_none()
            && self.activation_limit_lifted(player, source, ActivationAllowance::TwiceLoyalty)
        {
            return true;
        }
        let (activation_count, granted_limit) = if activation.tracking == ActivationTracking::None {
            (0, 1)
        } else if let Some((origin, _)) = granted {
            let origin = crate::state::RulesSource::Object(origin);
            let count = self
                .state
                .active_object(source)
                .into_iter()
                .flat_map(|object| &object.designations)
                .filter(|record| {
                    record.kind == super::activation::GRANTED_ACTIVATION_MARKER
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
        // Each added use of a power-up raises its one use (rule 602.5b).
        if activation.tracking == ActivationTracking::PowerUp && activation_count > 0 {
            let added =
                self.activation_limit_lift_count(player, source, ActivationAllowance::PowerUpAgain);
            return activation_count <= added;
        }
        match activation.tracking {
            ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) => self
                .rules_query()
                .controlled_snow_basic_land_count(player, land_type)
                .is_ok_and(|count| {
                    i64::from(activation_count) < count.saturating_mul(i64::from(granted_limit))
                }),
            tracking => activation_tracking_holds(tracking, activation_count, granted_limit),
        }
    }

    /// Which rule, other than a cost, stops this activation now. A rejected
    /// activation reports `cannot_pay` for each of them, so a diagnostic can
    /// ask here. `None` leaves the cost and the printed conditions.
    #[must_use]
    pub fn activation_refusal(
        &self,
        player: PlayerId,
        selected: super::AbilityActivation,
    ) -> Option<&'static str> {
        let ability =
            self.effective_activated_ability_definition(selected.source, selected.ability_ordinal)?;
        let activation = ability.activation.as_ref()?;
        let source = selected.source;
        let prohibited = self.activated_abilities_prohibited(source, player)
            || self.activation_described_prohibited(player, source, Some(activation))
            || (!activation.is_mana_ability && self.split_second_on_stack().unwrap_or(true));
        if prohibited && !self.pays_special_action(selected) {
            return Some("activation_prohibited");
        }
        let loyalty = activation.loyalty_cost.is_some();
        let instant = self.lifts_sorcery_timing(player, source, ability);
        if (loyalty || activation.timing == ActivationTiming::Sorcery)
            && !(instant || self.sorcery_timing(player))
        {
            return Some("sorcery_timing");
        }
        if (!instant || activation.timing != ActivationTiming::Sorcery)
            && !self.activation_window_holds(player, source, activation.timing)
        {
            return Some("activation_timing");
        }
        if (loyalty && !super::loyalty_activation::allowed(self, player, selected, ability))
            || !self.activation_uses_remain(player, selected, ability)
        {
            return Some("activation_limit");
        }
        None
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

/// Whether the ability's condition program accepts its source and the
/// activating player (rule 602.5b). `None` is a condition that cannot be
/// evaluated. One call runs one program.
pub(super) fn ability_condition_holds(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    source: ObjectId,
    player: PlayerId,
) -> Option<bool> {
    let program = ability.programs.condition?;
    let source = ObjectReference::Live(source);
    super::condition_program::holds(query, program, &source, player).ok()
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
    (!on_activators_turn || turn.player.active() == Some(activator))
        && step_is(step, turn.phase, turn.step)
        && !(step == TriggerStep::SecondMainPhase && turn.past_second_main())
}

/// Whether this place in the turn is the named step or phase.
pub(super) fn step_is(step: TriggerStep, phase: PhaseKind, kind: Option<StepKind>) -> bool {
    content_step(step).map_or_else(
        || matches!(phase, PhaseKind::PrecombatMain | PhaseKind::PostcombatMain) && kind.is_none(),
        |place| place == (phase, kind),
    )
}

/// Whether the start of this part of the turn is the named step or phase.
pub(super) fn step_begins(step: TriggerStep, part: ScheduledPart) -> bool {
    match part {
        ScheduledPart::Phase(phase) => step_is(step, phase, None),
        ScheduledPart::Step(kind) => content_step(step).is_some_and(|(_, own)| own == Some(kind)),
        ScheduledPart::Turn(_) => false,
    }
}

/// The one place in the turn that the name denotes. "Each main phase" denotes
/// more than one, so it has none.
const fn content_step(step: TriggerStep) -> Option<(PhaseKind, Option<StepKind>)> {
    Some(match step {
        TriggerStep::Upkeep => (PhaseKind::Beginning, Some(StepKind::Upkeep)),
        TriggerStep::Draw => (PhaseKind::Beginning, Some(StepKind::Draw)),
        TriggerStep::BeginningOfCombat => (PhaseKind::Combat, Some(StepKind::BeginningOfCombat)),
        TriggerStep::DeclareBlockers => (PhaseKind::Combat, Some(StepKind::DeclareBlockers)),
        TriggerStep::EndOfCombat => (PhaseKind::Combat, Some(StepKind::EndOfCombat)),
        TriggerStep::FirstMainPhase => (PhaseKind::PrecombatMain, None),
        TriggerStep::SecondMainPhase | TriggerStep::PostcombatMainPhase => {
            (PhaseKind::PostcombatMain, None)
        }
        TriggerStep::Cleanup => (PhaseKind::Ending, Some(StepKind::Cleanup)),
        TriggerStep::End => (PhaseKind::Ending, Some(StepKind::End)),
        TriggerStep::MainPhase => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        PhaseKind, PlayerId, StepKind, TriggerStep, TurnMachineState, activation_tracking_holds,
        step_window_holds,
    };
    use crate::state::{Timestamp, TurnId};
    use vizier_content_magic::ActivationTracking;

    #[test]
    fn graveyard_types_stop_at_the_threshold_or_visit_each_candidate_once() {
        use crate::game::test_support::{
            BEARS, CARDS, FOREST, move_batch_to_zone, setup_battlefield,
        };
        use crate::state::{ObjectRole, ZoneKind};
        let (mut engine, _, _, cards, _) =
            setup_battlefield(vizier_core::MatchId([17; 16]), CARDS, &[BEARS, FOREST], &[]);
        let player = PlayerId(1);
        move_batch_to_zone(
            &mut engine,
            &cards,
            ZoneKind::Graveyard,
            Some(player),
            ObjectRole::ZoneCard,
            9,
        );
        let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)));
        assert_eq!(graveyard.len(), 2);
        for size in [50, 200, 800] {
            // Repeated observations of each type cannot raise the cardinality.
            let candidates = graveyard.iter().copied().cycle().take(size);
            for (minimum, expected_visits) in [(Some(2), 2), (Some(4), size), (None, size)] {
                let mut visits = 0;
                let count = engine
                    .rules_query()
                    .graveyard_type_count(candidates.clone().inspect(|_| visits += 1), minimum);
                assert_eq!(count, Some(2));
                assert_eq!(visits, expected_visits);
            }
        }
    }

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
                past_second_main: false,
                schedule: None,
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
