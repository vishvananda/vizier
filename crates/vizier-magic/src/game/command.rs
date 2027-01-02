use std::collections::VecDeque;
#[path = "command_outcome.rs"]
mod outcome;
pub(crate) use super::counter_kind::PLUS_ONE_PLUS_ONE_COUNTER;
use super::counter_kind::{
    MINUS_ONE_MINUS_ONE_COUNTER, MINUS_TWO_MINUS_ONE_COUNTER, MINUS_TWO_MINUS_TWO_COUNTER,
    MINUS_ZERO_MINUS_ONE_COUNTER, MINUS_ZERO_MINUS_TWO_COUNTER, PLUS_ONE_PLUS_TWO_COUNTER,
    PLUS_ONE_PLUS_ZERO_COUNTER, PLUS_TWO_PLUS_TWO_COUNTER, PLUS_TWO_PLUS_ZERO_COUNTER,
    PLUS_ZERO_PLUS_ONE_COUNTER, PLUS_ZERO_PLUS_TWO_COUNTER,
};
use super::life_gain_prohibition::allowed_at_boundary as life_gain_allowed;
use super::{
    BoundaryObservedTrigger, BoundaryTurnStart, BoundaryWork, CommandRejection, EngineFault,
    MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, MagicSubmission,
    ManaAbilityActivation, PendingWork, StoredOutcome,
};
use crate::state::{
    BoundaryStage, CauseRef, CharacteristicEffectOperation, CharacteristicRules, CommittedBatch,
    CommittedEvent, CommittedResult, EffectKindId, EventProvenance, EventTransaction,
    MagicEventKind, MagicState, MatchStatus, ObjectRole, PowerToughnessDelta, RulesSource,
    VisibilityScope, ZoneChangeContext, ZoneChangeRequest, apply_committed_batch_production,
    ensure_event_proposal_resolved, propose_zone_changes,
};
pub(super) use outcome::{faulted, rejected, same_transaction};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, EventSeq, PlayerId, StateRevision};
#[path = "command_accept.rs"]
mod accept;
#[path = "command_created_together.rs"]
pub(in crate::game) mod created_together;
#[path = "command_damage_toxic.rs"]
mod damage_toxic;
#[path = "command_draw.rs"]
mod draw;
#[path = "command_prepared.rs"]
mod prepared;
#[path = "command_zone_changes.rs"]
mod zone_changes;
use zone_changes::{stage_zone_changes, stage_zone_changes_with_attachment};
#[path = "command_trigger_modes.rs"]
pub(super) mod trigger_modes;
#[path = "command_zone_triggers.rs"]
mod zone_triggers;
use draw::stage_draw;
#[path = "command_random_regions.rs"]
mod random_regions;
use random_regions::stage_random_discard;
use zone_triggers::{collect_boundary_zone_triggers, collect_state_based_counter_removals};
#[path = "command_boundary.rs"]
mod boundary_work;
pub(in crate::game) use boundary_work::event_apply;
#[path = "command_commit.rs"]
mod commit;
pub(super) use commit::BoundaryPreparation;
#[path = "command_initial.rs"]
mod initial;
pub(super) use crate::state::{
    ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, ResolutionMutation as InitialMutation,
};
pub(in crate::game) use initial::conditional_zone_move_successor;
#[path = "command_resolution_pause.rs"]
mod resolution_pause;
pub(super) use resolution_pause::{ResolutionAnswers, ResolutionDecision};
#[path = "command_color_sets.rs"]
mod color_sets;
#[path = "command_supertype.rs"]
mod supertype;
#[cfg(test)]
use boundary_work::advance_state_based_slice;
use boundary_work::{
    BoundaryAdvance, BoundaryProgress, BoundaryTransactionPlan, MAXIMUM_BOUNDARY_WORK_BUDGET,
    advance_boundary_work, pending_work, run_state_based_transaction,
};
pub(super) use initial::initial_mutations;
use initial::stage_initial_mutations;

pub(super) const MAXIMUM_EVENT_TRANSACTION_ENTRIES: usize = 1_000_000;

pub(super) fn validate_boundary_work(engine: &MagicEngine) -> Result<(), EngineFault> {
    boundary_work::validate_boundary_work(engine)
}

#[derive(Clone, Default)]
pub(super) struct BoundaryPlan {
    /// Exact grant batches produced by typed reveal effects in this plan.
    pub reveal_grants: Vec<Vec<MagicEventKind>>,
    /// Source costs whose checked order must precede the remaining payment.
    pub payment_prefix: Vec<InitialMutation>,
    pub before: Vec<MagicEventKind>,
    pub before_zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub middle: Vec<MagicEventKind>,
    pub middle_zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub post_middle: Vec<MagicEventKind>,
    pub conditional_zone_moves: Vec<ConditionalZoneMovePlan>,
    pub library_edits: Vec<crate::state::LibraryEdit>,
    pub draws: Vec<super::draw::DrawInstruction>,
    /// The lifelink gains of the damage in this plan, once they are read. The
    /// draws that replace them are then in the plan.
    pub lifelink: Option<Vec<super::damage_life_gain::PlannedLifelink>>,
    /// Rare draw-replacement paths that must interleave kept draws, payments,
    /// and denied-card moves instead of grouping all draws before all moves.
    pub ordered_draws: Vec<InitialMutation>,
    pub random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    pub zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub post_zone_change_library_edits: Vec<crate::state::LibraryEdit>,
    pub after: Vec<MagicEventKind>,
    pub mana_activations: Vec<ManaActivationObservation>,
}

/// What the lifelink of committed damage events asks of the commit.
enum LifelinkPlan {
    Events(Vec<super::damage_life_gain::PlannedLifelink>),
    Draws(Box<BoundaryPlan>),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ManaActivationObservation {
    pub address: crate::state::FlowAddress,
    pub player: PlayerId,
    pub activation: ManaAbilityActivation,
}

#[derive(Clone, Default)]
pub(super) struct InitialPlan {
    pub(super) mutations: Vec<InitialMutation>,
    /// The lifelink gains that the plan of this damage read.
    pub(super) lifelink: Vec<super::damage_life_gain::PlannedLifelink>,
    pub(super) mana_activations: Vec<ManaActivationObservation>,
}

impl InitialPlan {
    fn events(
        mutations: Vec<MagicEventKind>,
        lifelink: Vec<super::damage_life_gain::PlannedLifelink>,
    ) -> Self {
        Self {
            mutations: vec![InitialMutation::Events(mutations)],
            lifelink,
            mana_activations: Vec::new(),
        }
    }
}

include!("command_effect_kinds.rs");

pub(super) const fn basic_land_type_effect_operation(
    land_type: vizier_content_magic::BasicLandType,
) -> EffectKindId {
    match land_type {
        vizier_content_magic::BasicLandType::Plains => SET_PLAINS_LAND_TYPE_EFFECT,
        vizier_content_magic::BasicLandType::Island => SET_ISLAND_LAND_TYPE_EFFECT,
        vizier_content_magic::BasicLandType::Swamp => SET_SWAMP_LAND_TYPE_EFFECT,
        vizier_content_magic::BasicLandType::Mountain => SET_MOUNTAIN_LAND_TYPE_EFFECT,
        vizier_content_magic::BasicLandType::Forest => SET_FOREST_LAND_TYPE_EFFECT,
    }
}

include!("command_counter_rules.rs");

pub(crate) fn characteristic_rules(pack: &crate::CardPack) -> CharacteristicRules {
    let mut rules = CharacteristicRules::default();
    rules.daybound = pack.bound_keywords[0];
    rules.land_type = pack.land_type();
    rules.hone = pack.puts_hone_counters();
    rules.no_rooms = !pack.has_rooms();
    // Attach cold evaluator & pack-index callbacks for static abilities, goad,
    // creature types, and graveyard-exile replacements.
    rules.set_rule_host(std::sync::Arc::new(pack.clone()));
    register_counter_rules(&mut rules);
    super::licid::register(&mut rules);
    super::aura_reincarnation::register(&mut rules);
    rules
        .register_effect_operation(
            PUMP_EFFECT,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .expect("unique built-in effect operation");
    rules
        .register_effect_operation(
            SET_BASE_POWER_TOUGHNESS_EFFECT,
            CharacteristicEffectOperation::SetPowerToughness {
                target_capture: 0,
                power_capture: Some(1),
                toughness_capture: Some(2),
            },
        )
        .expect("unique base power/toughness effect operation");
    rules
        .register_effect_operation(
            SET_BASE_POWER_EFFECT,
            CharacteristicEffectOperation::SetPowerToughness {
                target_capture: 0,
                power_capture: Some(1),
                toughness_capture: None,
            },
        )
        .expect("unique base-power effect operation");
    rules
        .register_effect_operation(
            SWITCH_POWER_TOUGHNESS_EFFECT,
            CharacteristicEffectOperation::SwitchPowerToughness { target_capture: 0 },
        )
        .expect("unique power/toughness switch effect operation");
    register_base_toughness_rule(&mut rules);
    rules
        .register_effect_operation(
            SUBSTITUTE_BASIC_LAND_TEXT_EFFECT,
            CharacteristicEffectOperation::SubstituteBasicLandType {
                target_capture: 0,
                from_capture: 1,
                to_capture: 2,
            },
        )
        .expect("unique basic-land text substitution operation");
    rules
        .register_effect_operation(
            SUBSTITUTE_COLOR_TEXT_EFFECT,
            CharacteristicEffectOperation::SubstituteColor {
                target_capture: 0,
                from_capture: 1,
                to_capture: 2,
            },
        )
        .expect("unique color text substitution operation");
    rules
        .register_effect_operation(
            CHANGE_CAPTURED_CARD_TYPES_EFFECT,
            CharacteristicEffectOperation::ChangeCapturedCardTypes {
                target_capture: 0,
                card_types_capture: 1,
                type_change_capture: 2,
                subtype_capture: 3,
            },
        )
        .expect("unique captured card-type operation");
    rules
        .register_effect_operation(
            super::lingering_static::SET_POWER_TOUGHNESS_TO_MANA_VALUE_EFFECT,
            crate::state::CharacteristicEffectOperation::SetPowerToughnessToManaValue,
        )
        .expect("unique mana-value power/toughness operation");
    rules
        .register_effect_operation(
            BECOME_COPY_EFFECT,
            CharacteristicEffectOperation::CopyValues,
        )
        .expect("unique copy effect operation");
    rules
        .register_effect_operation(
            REMOVE_ALL_ABILITIES_EFFECT,
            CharacteristicEffectOperation::RemoveAllAbilities,
        )
        .expect("unique ability-removal effect operation");
    color_sets::register(&mut rules);
    rules
        .register_effect_operation(
            GRANT_KEYWORD_EFFECT,
            CharacteristicEffectOperation::GrantKeyword {
                target_capture: 0,
                keyword_capture: 1,
            },
        )
        .expect("unique built-in effect operation");
    rules
        .register_effect_operation(
            REMOVE_KEYWORD_EFFECT,
            CharacteristicEffectOperation::RemoveKeyword { keyword_capture: 0 },
        )
        .expect("unique built-in effect operation");
    supertype::register(&mut rules);
    rules
        .register_effect_operation(
            BORROWED_ACTIVATION_EFFECT,
            CharacteristicEffectOperation::GrantAbilityInstance {
                target_capture: 0,
                ability_capture: 1,
            },
        )
        .expect("unique borrowed activation operation");
    rules
        .register_effect_operation(
            GRANT_WITH_SPENDING_EFFECT,
            CharacteristicEffectOperation::GrantAbilityWithSpending {
                target_capture: 0,
                ability_capture: 1,
                color_capture: 2,
            },
        )
        .expect("unique activation spending grant operation");
    rules
        .register_effect_operation(
            GRANTED_ABILITY_INSTANCE_EFFECT,
            CharacteristicEffectOperation::GrantAbilityInstance {
                target_capture: 0,
                ability_capture: 1,
            },
        )
        .expect("unique built-in effect operation");
    rules
        .register_effect_operation(
            GRANTED_ABILITY_EFFECT,
            CharacteristicEffectOperation::GrantAbility {
                target_capture: 0,
                ability_capture: 1,
            },
        )
        .expect("unique built-in effect operation");
    rules
        .register_effect_operation(
            LAND_TYPE_LANDWALK_EFFECT,
            CharacteristicEffectOperation::GrantLandTypeLandwalk {
                target_capture: 0,
                land_type_capture: 1,
                snow: false,
            },
        )
        .expect("unique chosen-landwalk effect operation");
    rules
        .register_effect_operation(
            SNOW_LAND_TYPE_LANDWALK_EFFECT,
            CharacteristicEffectOperation::GrantLandTypeLandwalk {
                target_capture: 0,
                land_type_capture: 1,
                snow: true,
            },
        )
        .expect("unique chosen-snow-landwalk effect operation");
    rules
        .register_effect_operation(
            SET_CONTROLLER_EFFECT,
            CharacteristicEffectOperation::SetController {
                target_capture: 0,
                controller_capture: 1,
            },
        )
        .expect("unique controller effect operation");
    for land_type in vizier_content_magic::BasicLandType::ALL {
        let Some(subtype) = pack
            .catalog()
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
        else {
            continue;
        };
        let Some(card) = pack.id_for_name(land_type.oracle_name()) else {
            continue;
        };
        let Some(mana_ability) = pack
            .mana_ability_definitions(card)
            .first()
            .map(|ability| ability.id)
        else {
            continue;
        };
        rules
            .register_basic_land_type(land_type, subtype, mana_ability)
            .expect("unique basic-land type registration");
        rules
            .register_effect_operation(
                basic_land_type_effect_operation(land_type),
                CharacteristicEffectOperation::SetBasicLandType {
                    target_capture: 0,
                    subtype,
                    mana_ability,
                },
            )
            .expect("unique source-bounded basic-land type effect");
    }
    super::face_down_cast::register_face_down_profile(pack, &mut rules);
    rules
}

impl MagicEngine {
    #[must_use]
    pub fn state(&self) -> &crate::state::MagicState {
        &self.state
    }

    #[must_use]
    pub fn batches(&self) -> &[CommittedBatch] {
        &self.batches
    }

    pub fn submit(&mut self, meta: MagicCommandMeta, command: MagicCommand) -> MagicOutcome {
        let _fences = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::in_flight::UnhashedFences::enter);
        let _cached_fence = self
            .cached_state_hash()
            .map(|hash| super::in_flight::CachedFenceHash::enter(&self.state, hash));
        let _verification = (self.execution_mode == crate::ExecutionMode::Checked)
            .then(crate::state::MemoVerification::enter);
        let _span = crate::state::profile::span("submit_once");
        let outcome = self.submit_once(meta, command);
        if matches!(outcome, MagicOutcome::WorkYield(_)) {
            return self.finish_yielded_work();
        }
        outcome
    }

    #[cold]
    #[inline(never)]
    fn finish_yielded_work(&mut self) -> MagicOutcome {
        loop {
            let Some(resumed) = self.resume_work_tracked() else {
                return faulted(EngineFault::DecisionRouting);
            };
            if !matches!(resumed.outcome, MagicOutcome::WorkYield(_)) {
                return resumed.outcome;
            }
        }
    }

    /// Run the ordinary synchronous submission while retaining its receipt owner.
    #[doc(hidden)]
    pub fn submit_completed_tracked(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicSubmission {
        let mut submission = self.submit_tracked(meta, command);
        while matches!(submission.outcome, MagicOutcome::WorkYield(_)) {
            let Some(resumed) = self.resume_work_tracked() else {
                submission.outcome = faulted(EngineFault::DecisionRouting);
                return submission;
            };
            submission = resumed;
        }
        submission
    }

    #[doc(hidden)]
    pub fn set_work_budget(&mut self, work_budget: u32) -> Result<(), EngineFault> {
        if work_budget == 0 || work_budget > MAXIMUM_BOUNDARY_WORK_BUDGET {
            return Err(EngineFault::ZeroStateBasedWorkBudget);
        }
        if self.boundary_work.is_some() {
            return Err(EngineFault::DecisionRouting);
        }
        self.work_budget = work_budget;
        Ok(())
    }

    /// The receipt-owning command, including work executing a recorded answer.
    #[must_use]
    #[doc(hidden)]
    pub fn pending_work_meta(&self) -> Option<MagicCommandMeta> {
        self.pending_work_receipt().map(|stored| stored.meta)
    }

    #[doc(hidden)]
    pub fn resume_work_tracked(&mut self) -> Option<MagicSubmission> {
        let meta = self.pending_work_meta()?;
        let (_, outcome) = self.resume_work_untracked()?;
        let key = (meta.actor, meta.command_id);
        let stored = self
            .idempotency
            .get_mut(&key)
            .expect("yielded command has an idempotency record");
        stored.outcome = outcome.clone();
        self.adopt_opened_decision(key);
        Some(MagicSubmission {
            outcome,
            replayed: false,
            receipt_identity: key,
        })
    }

    pub(super) fn resume_work_untracked(&mut self) -> Option<(MagicCommandMeta, MagicOutcome)> {
        let work = *self.boundary_work.take()?;
        let meta = work.meta;
        let outcome = self.resume_boundary_work(work);
        Some((meta, outcome))
    }
    #[doc = "# Panics\nPanics if yielded work has no owning command metadata."]
    pub fn submit_tracked(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicSubmission {
        let key = self.resume_key(meta, &command);
        let replayed = self.idempotency.get(&key).is_some_and(|stored| {
            stored.meta == meta && stored.command == command || stored.has_resume(meta, &command)
        });
        let _fences = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::in_flight::UnhashedFences::enter);
        let _cached_fence = self
            .cached_state_hash()
            .map(|hash| super::in_flight::CachedFenceHash::enter(&self.state, hash));
        let _verification = (self.execution_mode == crate::ExecutionMode::Checked)
            .then(crate::state::MemoVerification::enter);
        let _span = crate::state::profile::span("submit_once");
        let outcome = self.submit_once(meta, command);
        let receipt_identity = match &outcome {
            MagicOutcome::Committed(batch) => (batch.actor, batch.command),
            MagicOutcome::WorkYield(_) => {
                let owner = self.pending_work_meta().expect("yielded command owns work");
                (owner.actor, owner.command_id)
            }
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) => (meta.actor, meta.command_id),
            _ => key,
        };
        MagicSubmission {
            outcome,
            replayed,
            receipt_identity,
        }
    }

    /// Search-only entry point used by [`HypotheticalPosition`] when its
    /// caller discards completed history immediately after the transition.
    /// In-flight and work-yielding commands still record idempotency receipts
    /// so decision resumption remains identical to [`Self::submit_tracked`].
    pub(super) fn submit_search_command(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let _fences = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::in_flight::UnhashedFences::enter);
        let _suppress = (self.execution_mode == crate::ExecutionMode::Search)
            .then(super::search_history::SuppressSearchEvents::enter);
        let _verification = (self.execution_mode == crate::ExecutionMode::Checked)
            .then(crate::state::MemoVerification::enter);
        let _span = crate::state::profile::span("submit_once");
        self.submit_once_inner(meta, command, false)
    }

    fn submit_once(&mut self, meta: MagicCommandMeta, command: MagicCommand) -> MagicOutcome {
        self.submit_once_inner(meta, command, true)
    }

    fn submit_once_inner(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
        record_completed_idempotency: bool,
    ) -> MagicOutcome {
        match &command {
            MagicCommand::PassPriority
            | MagicCommand::PlayLand { .. }
            | MagicCommand::PlayBackFace { .. }
            | MagicCommand::ActivateManaAbility { .. }
            | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
            | MagicCommand::ActivateAbility { .. }
            | MagicCommand::TakeSpecialAction { .. }
            | MagicCommand::CastSpell { .. }
            | MagicCommand::DeclareAttackers { .. }
            | MagicCommand::DeclareBlockers { .. }
            | MagicCommand::AssignCombatDamage { .. }
            | MagicCommand::ChooseStartingPlayer { .. }
            | MagicCommand::KeepOpeningHand
            | MagicCommand::Mulligan
            | MagicCommand::Concede => {
                self.submit_action(meta, command, record_completed_idempotency)
            }
            MagicCommand::ChoosePayment { .. } => self.resume_payment(meta, command),
            MagicCommand::ChooseTargets { .. }
                if !self.in_flight.as_ref().is_some_and(|in_flight| {
                    matches!(
                        in_flight.stage,
                        super::in_flight::InFlightStage::EntryValues(_)
                            | super::in_flight::InFlightStage::PlayerChoice { .. }
                    )
                }) =>
            {
                self.resume_target(meta, command)
            }
            _ => self.submit_resume_slow(meta, command, record_completed_idempotency),
        }
    }

    #[cold]
    #[inline(never)]
    fn submit_resume_slow(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
        record_completed_idempotency: bool,
    ) -> MagicOutcome {
        if matches!(command, MagicCommand::ChooseValue { .. })
            && !super::entry_values::is_pending(self)
        {
            return super::value_choice::resume(self, meta, command);
        }
        if super::entry_values::handles(self, &command) {
            return super::entry_values::resume(self, meta, command);
        }
        if super::resolution_evaluation::devour::handles(self, &command) {
            return super::resolution_evaluation::devour::resume(self, meta, command);
        }
        if super::entry_exile::handles(self, &command) {
            return super::entry_exile::resume(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseTriggerOrder { .. }) {
            return super::trigger_order::resume(self, meta, command);
        }
        if matches!(
            command,
            MagicCommand::ChooseObjectGroup { .. } | MagicCommand::DecisionCancellation { .. }
        ) && super::resolution_object_payment::is_pending(self)
        {
            return super::resolution_object_payment::resume(self, meta, command);
        }
        if matches!(command, MagicCommand::DecisionCancellation { .. })
            && super::any_player_sacrifice_damage::is_pending(self)
        {
            return super::any_player_sacrifice_damage::resume(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseModes { .. })
            || matches!(command, MagicCommand::DecisionCancellation { .. })
                && self.in_flight.as_ref().is_some_and(|in_flight| {
                    matches!(
                        in_flight.stage,
                        super::in_flight::InFlightStage::Modes { .. }
                    )
                })
        {
            return self.resume_modes(meta, command);
        }
        if matches!(command, MagicCommand::ChooseVariables { .. })
            || matches!(command, MagicCommand::DecisionCancellation { .. })
                && self.in_flight.as_ref().is_some_and(|in_flight| {
                    matches!(
                        in_flight.stage,
                        super::in_flight::InFlightStage::Variables { .. }
                    )
                })
        {
            return self.resume_variables(meta, command);
        }
        if matches!(command, MagicCommand::ChooseObject { .. })
            || matches!(command, MagicCommand::DecisionCancellation { .. })
                && self.in_flight.as_ref().is_some_and(|in_flight| {
                    matches!(
                        in_flight.stage,
                        super::in_flight::InFlightStage::ObjectChoice { .. }
                    )
                })
        {
            return self.resume_object_choice(meta, command);
        }
        if matches!(command, MagicCommand::ChooseTappedState { .. })
            || matches!(command, MagicCommand::DecisionCancellation { .. })
                && self.in_flight.as_ref().is_some_and(|in_flight| {
                    matches!(
                        in_flight.stage,
                        super::in_flight::InFlightStage::TapStateChoice { .. }
                    )
                })
        {
            return self.resume_tap_state_choice(meta, command);
        }
        if matches!(command, MagicCommand::ChooseBasicLandType { .. }) {
            return super::entry_values::resume(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseTextWordSubstitution { .. }) {
            return self.resume_text_word_choice(meta, command);
        }
        if matches!(command, MagicCommand::ChooseTargets { .. })
            && self.in_flight.as_ref().is_some_and(|in_flight| {
                matches!(
                    in_flight.stage,
                    super::in_flight::InFlightStage::PlayerChoice { .. }
                )
            })
        {
            return self.resume_player_choice(meta, command);
        }
        if matches!(command, MagicCommand::DecisionCancellation { .. })
            && self.in_flight.as_ref().is_some_and(super::gift::pending)
        {
            return super::gift::cancel(self, meta, command);
        }
        if matches!(
            command,
            MagicCommand::ChooseTargets { .. } | MagicCommand::DecisionCancellation { .. }
        ) {
            return self.resume_target(meta, command);
        }
        if matches!(command, MagicCommand::ChoosePayment { .. }) {
            return self.resume_payment(meta, command);
        }
        if matches!(command, MagicCommand::ChooseManaAbility { .. }) {
            if super::payment::resolution_mana::active(self) {
                return super::payment::resolution_mana::resume(self, meta, command);
            }
            return super::forced_mana_transfer::resume(self, meta, &command);
        }
        if matches!(command, MagicCommand::ChooseDamageInterception { .. }) {
            return self.resume_damage_order(meta, command);
        }
        if matches!(command, MagicCommand::ChooseReplacement { .. }) {
            return super::skip_replacement::resume(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseObjectGroup { .. }) {
            return self.resume_object_group(meta, command);
        }
        if matches!(command, MagicCommand::ChooseVenture { .. }) {
            return super::resolution_evaluation::resume_venture(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseProliferate { .. }) {
            return super::resolution_evaluation::resume_proliferate(self, meta, command);
        }
        if matches!(command, MagicCommand::ChooseComponent { .. }) {
            if super::resolution_evaluation::outside_card::pending(self) {
                return super::resolution_evaluation::outside_card::resume(self, meta, &command);
            }
            return super::outside_game_replacement::resume(self, meta, &command);
        }
        if matches!(command, MagicCommand::ChooseDiscardPlacement { .. }) {
            return super::discard_replacement::resume(self, meta, command);
        }
        self.submit_action(meta, command, record_completed_idempotency)
    }

    fn submit_action(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
        record_completed_idempotency: bool,
    ) -> MagicOutcome {
        let key = (meta.actor, meta.command_id);
        if !self.idempotency.is_empty()
            && let Some(stored) = self.idempotency.get(&key)
        {
            return Self::replay_stored_action(stored, &meta, &command);
        }
        let outcome = if let Err(code) = self.validate_meta(meta) {
            rejected(code)
        } else if matches!(self.state.status, MatchStatus::Ended { .. })
            || matches!(
                self.active_game().status,
                crate::state::GameInstanceStatus::Complete { .. }
            )
        {
            rejected(CommandRejection::GameEnded)
        } else if matches!(command, MagicCommand::Concede) {
            return self.submit_concede_slow(key, meta, command);
        } else if self.in_flight.is_some()
            || self.boundary_work.is_some()
            || !matches!(
                self.active_game().execution,
                crate::state::ExecutionState::Ready
            )
        {
            rejected(CommandRejection::DecisionPending)
        } else {
            self.execute(meta, &command)
        };
        if record_completed_idempotency
            || self.in_flight.is_some()
            || self.boundary_work.is_some()
            || matches!(outcome, MagicOutcome::WorkYield(_))
        {
            self.idempotency.insert(
                key,
                StoredOutcome {
                    meta,
                    command,
                    resumes: Vec::new(),
                    outcome: outcome.clone(),
                },
            );
        }
        outcome
    }

    #[cold]
    #[inline(never)]
    fn replay_stored_action(
        stored: &StoredOutcome,
        meta: &MagicCommandMeta,
        command: &MagicCommand,
    ) -> MagicOutcome {
        stored
            .replay(meta, command)
            .cloned()
            .unwrap_or_else(|_| rejected(CommandRejection::CommandIdPayloadMismatch))
    }

    #[cold]
    #[inline(never)]
    fn submit_concede_slow(
        &mut self,
        key: (ActorId, ClientCommandId),
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let outcome = super::concession::submit(self, meta);
        if self.boundary_work.is_some()
            && matches!(
                outcome,
                MagicOutcome::Rejected(CommandRejection::DecisionPending)
            )
        {
            // A prior transaction owns execution. This request has not
            // been admitted; retry it through revision validation after
            // that transaction finishes, including any game handoff.
            return outcome;
        }
        self.idempotency.insert(
            key,
            StoredOutcome {
                meta,
                command,
                resumes: Vec::new(),
                outcome: outcome.clone(),
            },
        );
        outcome
    }

    pub(super) fn execute(
        &mut self,
        meta: MagicCommandMeta,
        command: &MagicCommand,
    ) -> MagicOutcome {
        match command {
            MagicCommand::PassPriority => self.pass_priority(meta),
            MagicCommand::PlayLand { object } => self.play_land(meta, *object),
            MagicCommand::ActivateManaAbility { activation } => {
                self.activate_mana_ability(meta, *activation)
            }
            MagicCommand::CastSpell { object } => self.begin_cast(meta, *object),
            MagicCommand::DeclareAttackers {
                attacker_defenders,
                attackers,
                defender,
                bands,
            } => self.declare_attackers(meta, attackers, *defender, bands, attacker_defenders),
            MagicCommand::DeclareBlockers { blocks } => self.declare_blockers(meta, blocks),
            _ => self.execute_cold(meta, command),
        }
    }

    #[cold]
    #[inline(never)]
    fn execute_cold(&mut self, meta: MagicCommandMeta, command: &MagicCommand) -> MagicOutcome {
        match command {
            MagicCommand::ChooseStartingPlayer { on_play } => {
                super::opening_start::choose(self, meta, *on_play)
            }
            MagicCommand::KeepOpeningHand => super::mulligan::declare(self, meta, false),
            MagicCommand::Mulligan => super::mulligan::declare(self, meta, true),
            MagicCommand::Concede => super::concession::submit(self, meta),
            MagicCommand::PlayBackFace { object } => self.play_back_face(meta, *object),
            MagicCommand::ActivateManaAbilityWithTriggeredMana {
                activation,
                accepted,
            } => self.activate_mana_ability_with_triggered_mana(meta, *activation, accepted),
            MagicCommand::ActivateAbility { activation } => {
                if super::plot::is_plot_action(self, *activation) {
                    super::plot::execute(self, meta, *activation)
                } else if super::suspend::is_suspend_action(self, *activation) {
                    super::suspend::begin(self, meta, *activation)
                } else if super::hidden_agenda::is_action(self, *activation) {
                    super::hidden_agenda::turn_face_up(self, meta, activation.source)
                } else if super::manifest::is_face_up_action(self, *activation) {
                    super::manifest::turn_face_up(self, meta, activation.source)
                } else if super::morph::is_morph_action(self, *activation) {
                    super::morph::execute(self, meta, activation.source)
                } else if super::blitz::ability(self, activation.source)
                    .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
                    || super::dash::ability(self, activation.source)
                        .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
                    || super::warp::ability(self, activation.source)
                        .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
                {
                    rejected(CommandRejection::UnknownAbility)
                } else if super::attached_restriction_ignore::ability(self, *activation).is_some() {
                    super::attached_restriction_ignore::begin(self, meta, *activation)
                } else if super::foretell::is_action(self, *activation) {
                    super::foretell::execute(self, meta, activation.source)
                } else {
                    self.begin_activation(meta, *activation)
                }
            }
            MagicCommand::TakeSpecialAction { effect } => {
                if super::life_paid_mana::permission(self.rules_query(), *effect).is_some() {
                    super::life_paid_mana::activate(self, meta, *effect)
                } else {
                    self.begin_effect_payment_special_action(meta, *effect)
                }
            }
            MagicCommand::AssignCombatDamage { assignments } => {
                self.assign_combat_damage(meta, assignments)
            }
            MagicCommand::PassPriority
            | MagicCommand::PlayLand { .. }
            | MagicCommand::ActivateManaAbility { .. }
            | MagicCommand::CastSpell { .. }
            | MagicCommand::DeclareAttackers { .. }
            | MagicCommand::DeclareBlockers { .. } => unreachable!("handled in execute"),
            MagicCommand::ChooseModes { .. }
            | MagicCommand::ChooseTriggerOrder { .. }
            | MagicCommand::ChooseVariables { .. }
            | MagicCommand::ChooseTargets { .. }
            | MagicCommand::ChooseObject { .. }
            | MagicCommand::ChooseTappedState { .. }
            | MagicCommand::ChooseBasicLandType { .. }
            | MagicCommand::ChooseTextWordSubstitution { .. }
            | MagicCommand::ChooseManaAbility { .. }
            | MagicCommand::ChooseDamageInterception { .. }
            | MagicCommand::ChooseReplacement { .. }
            | MagicCommand::ChooseObjectGroup { .. }
            | MagicCommand::ChooseProliferate { .. }
            | MagicCommand::ChooseVenture { .. }
            | MagicCommand::ChooseComponent { .. }
            | MagicCommand::ChooseDiscardPlacement { .. }
            | MagicCommand::DecisionCancellation { .. }
            | MagicCommand::ChooseValue { .. }
            | MagicCommand::ChoosePayment { .. } => faulted(EngineFault::DecisionRouting),
        }
    }

    pub(super) fn validate_meta(&self, meta: MagicCommandMeta) -> Result<(), CommandRejection> {
        if meta.match_id != self.match_id() {
            return Err(CommandRejection::WrongMatch);
        }
        if meta.base_revision != self.state.revision {
            return Err(CommandRejection::StaleRevision);
        }
        // The rules engine validates the subject. Hosts authenticate the actor
        // against the current decision authority before submitting commands.
        if self.decision_authority(meta.player).is_none() {
            return Err(CommandRejection::UnknownPlayer);
        }
        if meta.actor.0 == 0 {
            return Err(CommandRejection::InvalidActor);
        }
        Ok(())
    }

    pub(super) fn resume_key(
        &self,
        meta: MagicCommandMeta,
        command: &MagicCommand,
    ) -> (ActorId, ClientCommandId) {
        if let Some(in_flight) = &self.in_flight
            && in_flight.matches_resume_meta(meta)
            && in_flight.decision_player == meta.player
        {
            return (in_flight.meta.actor, in_flight.meta.command_id);
        }
        self.idempotency
            .iter()
            .find_map(|(key, stored)| (stored.has_resume(meta, command)).then_some(*key))
            .unwrap_or((meta.actor, meta.command_id))
    }

    pub(super) fn commit(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        mutations: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        let _span = crate::state::profile::span("commit");
        let lifelink = match self.lifelink_plan(&mutations) {
            Ok(LifelinkPlan::Draws(plan)) => return self.commit_plan(meta, source, *plan),
            Ok(LifelinkPlan::Events(lifelink)) => lifelink,
            Err(error) => return faulted(error),
        };
        let mutations = super::face_down_cast::events_with_reveals(self, mutations);
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let progress = match run_state_based_transaction(
            &mut self.state,
            crate::game::query_environment::RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            ),
            BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes: Vec::new(),
                initial: InitialPlan::events(mutations, lifelink),
                priority_holder: None,
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
        ) {
            Ok(progress) => progress,
            Err(error) => return faulted(error),
        };
        self.finish_boundary_progress(meta, base_revision, progress)
    }

    /// Combat damage is committed without a plan. A lifelink gain that its
    /// player replaces with draws needs one. The reading of the gains goes on
    /// to the staging either way.
    fn lifelink_plan(&self, mutations: &[MagicEventKind]) -> Result<LifelinkPlan, EngineFault> {
        let query = self.rules_query();
        let planned = super::damage_life_gain::planned(query, mutations)?;
        let draws = super::life_replacement::lifelink_draws(query, &planned)?;
        Ok(if draws.is_empty() {
            LifelinkPlan::Events(planned)
        } else {
            LifelinkPlan::Draws(Box::new(BoundaryPlan {
                before: mutations.to_vec(),
                draws,
                lifelink: Some(planned),
                ..BoundaryPlan::default()
            }))
        })
    }

    pub(super) fn commit_with_state_based(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        mutations: Vec<MagicEventKind>,
        priority_holder: PlayerId,
    ) -> MagicOutcome {
        if self.execution_mode != crate::ExecutionMode::Checked
            && self.work_budget != 0
            && self.in_flight.is_none()
            && self.boundary_work.is_none()
            && self.state.instances.len() == 1
        {
            let mut plan = BoundaryPlan {
                before: mutations,
                ..BoundaryPlan::default()
            };
            if let Some(outcome) = self.try_commit_settled_boundary_plan(
                meta,
                &source,
                &mut plan,
                Some(priority_holder),
            ) {
                return outcome;
            }
            return self.commit_with_state_based_slow(meta, source, plan.before, priority_holder);
        }
        self.commit_with_state_based_slow(meta, source, mutations, priority_holder)
    }

    pub(in crate::game) fn commit_with_state_based_slow(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        mutations: Vec<MagicEventKind>,
        priority_holder: PlayerId,
    ) -> MagicOutcome {
        let _span = crate::state::profile::span("commit_with_state_based");
        let lifelink = match self.lifelink_plan(&mutations) {
            Ok(LifelinkPlan::Draws(plan)) => {
                return self.commit_with_state_based_plan(meta, source, *plan, priority_holder);
            }
            Ok(LifelinkPlan::Events(lifelink)) => lifelink,
            Err(error) => return faulted(error),
        };
        let mutations = super::face_down_cast::events_with_reveals(self, mutations);
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let progress = match run_state_based_transaction(
            &mut self.state,
            crate::game::query_environment::RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            )
            .ordering(&self.count_order),
            BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes: Vec::new(),
                initial: InitialPlan::events(mutations, lifelink),
                priority_holder: Some(priority_holder),
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
        ) {
            Ok(progress) => progress,
            Err(error) => return faulted(error),
        };
        self.finish_boundary_progress(meta, base_revision, progress)
    }

    pub(super) fn commit_turn_start_with_state_based(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: TurnStartPlan,
        active_player: PlayerId,
    ) -> MagicOutcome {
        let (initial_prefixes, mutations) = plan.into_staging(active_player);
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let progress = match run_state_based_transaction(
            &mut self.state,
            crate::game::query_environment::RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            ),
            BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes,
                initial: InitialPlan {
                    lifelink: Vec::new(),
                    mutations,
                    mana_activations: Vec::new(),
                },
                priority_holder: Some(active_player),
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
        ) {
            Ok(progress) => progress,
            Err(error) => return faulted(error),
        };
        self.finish_boundary_progress(meta, base_revision, progress)
    }

    fn finish_boundary_progress(
        &mut self,
        meta: MagicCommandMeta,
        base_revision: StateRevision,
        progress: BoundaryProgress,
    ) -> MagicOutcome {
        match progress {
            BoundaryProgress::Complete(events) => self.accept_events(meta, base_revision, events),
            BoundaryProgress::Yielded(work) => {
                let pending = pending_work(&work);
                self.boundary_work = Some(work);
                MagicOutcome::WorkYield(pending)
            }
            BoundaryProgress::LegendChoice(work, group) => {
                boundary_work::commit_state_based_choice(self, *work, &group)
            }
        }
    }

    pub(in crate::game) fn resume_boundary_work(&mut self, mut work: BoundaryWork) -> MagicOutcome {
        if work.stage == BoundaryStage::Evaluation {
            return super::resolution_evaluation::resume_work(self, work);
        }
        let meta = work.meta;
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        if work.stage == BoundaryStage::SubgameReturn
            && let Err(error) = boundary_work::stage_subgame_return(self, &mut work)
        {
            return faulted(error);
        }
        match advance_boundary_work(&mut work, self.query_environment(), self.execution_mode) {
            Err(error) => faulted(error),
            Ok(BoundaryAdvance::Yielded) => {
                let pending = pending_work(&work);
                self.boundary_work = Some(Box::new(work));
                MagicOutcome::WorkYield(pending)
            }
            Ok(BoundaryAdvance::Complete(events)) => {
                self.state = work.working_state;
                crate::state::forget_derived(&self.state);
                self.accept_events(meta, base_revision, events)
            }
            Ok(BoundaryAdvance::LegendChoice(group)) => {
                boundary_work::commit_state_based_choice(self, work, &group)
            }
        }
    }

    fn begin_pending_trigger_target(&mut self, meta: MagicCommandMeta) {
        if self.in_flight.is_some() {
            return;
        }
        let Some((object, controller, choices, groups)) = self
            .stack_objects()
            .iter()
            .copied()
            .rev()
            .find_map(|object| {
                let ability = self.state.objects().get(object).and_then(|object| {
                    let ObjectRole::StackAbility(ability) = &object.role else {
                        return None;
                    };
                    Some(ability)
                })?;
                let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
                self.is_pending_trigger_target(subject).then(|| {
                    (
                        object,
                        ability.controller,
                        // A drawn mode is already on the ability.
                        ability.choices.clone(),
                        self.legal_target_groups_for_subject_with_choices(
                            subject,
                            &ability.choices,
                        ),
                    )
                })
            })
        else {
            return;
        };
        if !super::actions::target_groups_have_completion(&groups) {
            return;
        }
        let subject = super::in_flight::InFlightSubject::ResolutionAbility(object);
        let controller_groups = self.target_groups_with_chooser(
            subject,
            &choices,
            &groups,
            vizier_content_magic::TargetChooser::AbilityController,
            None,
        );
        // Trigger targets use the same split-authority ordering as activated
        // targets: the ability controller announces their groups first, then
        // an opponent chooses the remaining groups. The command that opened
        // this boundary may have been a priority pass by another player, so its
        // origin stays in `meta` while target authority is derived separately.
        if controller_groups.is_empty() {
            let _ = self.suspend_for_opponent_target_groups(meta, subject, choices);
        } else {
            self.in_flight = super::in_flight::InFlightAction::for_trigger_targets(
                &self.state,
                meta,
                object,
                controller,
                controller_groups,
                choices,
            )
            .ok();
        }
    }

    /// Replays committed semantic events through the production reducer.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-contiguous revision or any state/hash
    /// mismatch.
    pub fn production_replay(
        state: crate::state::MagicState,
        batches: &[CommittedBatch],
    ) -> Result<crate::state::MagicState, super::ReplayError> {
        Self::production_replay_inner(state, batches, None)
    }

    /// Replays an untrusted journal with its frozen cardpack.
    ///
    /// # Errors
    /// Returns an error for incompatible content or invalid event history.
    pub fn production_replay_with_pack(
        state: crate::state::MagicState,
        batches: &[CommittedBatch],
        pack: &crate::CardPack,
    ) -> Result<crate::state::MagicState, super::ReplayError> {
        crate::state::validate_pinned_content(&state, pack).map_err(|_| {
            super::ReplayError::EventApply(crate::state::EventApplyError::Precondition)
        })?;
        Self::production_replay_inner(state, batches, Some(pack.catalog()))
    }

    fn production_replay_inner(
        mut state: crate::state::MagicState,
        batches: &[CommittedBatch],
        catalog: Option<&vizier_content_magic::DefinitionCatalog>,
    ) -> Result<crate::state::MagicState, super::ReplayError> {
        // Building the incremental tree traverses the whole state, so it pays
        // for itself only across several batches. A replay of one batch
        // compares the canonical hash that batch recorded instead.
        let mut state_hash = (batches.len() > 1).then(|| {
            #[cfg(any(test, feature = "runtime-profiling"))]
            crate::state::profile::record_incremental_hash_initialization();
            crate::state::IncrementalStateHash::from_state(&state)
        });
        for batch in batches {
            if state.revision != batch.base_revision {
                return Err(super::ReplayError::NonContiguousRevision);
            }
            if batch.base_revision.0.checked_add(1).map(StateRevision) != Some(batch.revision)
                || batch.events.first().map(|event| event.sequence) != Some(batch.first_event)
                || batch.events.first().map(|event| event.provenance.cause)
                    != Some(CauseRef::Command(batch.command))
                || batch.actor.0 == 0
                || batch.result != CommittedResult::Applied
                || batch
                    .events
                    .iter()
                    .any(|event| event.provenance.transaction != state.next_transaction)
            {
                return Err(super::ReplayError::InconsistentBatch);
            }
            match catalog {
                Some(catalog) => {
                    crate::state::apply_committed_batch_pinned(&mut state, &batch.events, catalog)
                }
                None => apply_committed_batch_production(&mut state, &batch.events),
            }
            .map_err(super::ReplayError::EventApply)?;
            let root = match &mut state_hash {
                Some(state_hash) => {
                    state_hash.refresh_after_batch(&state, &batch.events);
                    #[cfg(any(test, feature = "runtime-profiling"))]
                    crate::state::profile::record_incremental_hash_batch_update();
                    state_hash.root()
                }
                None => state.canonical_hash(),
            };
            if state.revision != batch.revision
                || state.event_chain_hash != batch.event_chain_hash
                || root != batch.state_hash
            {
                return Err(super::ReplayError::HashMismatch);
            }
        }
        // The complete reference comparison anchors the incremental root once
        // per replay rather than once per batch. A section the refresh missed
        // either reaches a later batch's recorded hash above or survives into
        // this comparison, so the replay still rejects it; only a second full
        // hash of every intermediate state is gone.
        #[cfg(any(test, feature = "runtime-profiling"))]
        if let Some(state_hash) = &state_hash {
            crate::state::profile::record_incremental_hash_reference_check();
            if state.canonical_hash() != state_hash.root() {
                return Err(super::ReplayError::HashMismatch);
            }
        }
        Ok(state)
    }
}

pub(super) struct TurnStartPlan {
    pub(super) before: Vec<MagicEventKind>,
    pub(super) cleanup: Vec<ZoneChangeRequest>,
    pub(super) after_cleanup: Vec<MagicEventKind>,
    pub(super) untap_expirations: Vec<MagicEventKind>,
    pub(super) phasing: Vec<MagicEventKind>,
    pub(super) after: Vec<MagicEventKind>,
    /// Whether a turn starts with this boundary.
    pub(super) turn_starts: bool,
}

struct StagedInitial {
    events: Vec<CommittedEvent>,
    turn_start: Option<(PlayerId, CheckedI64)>,
    priority_holder: Option<PlayerId>,
}

pub(in crate::game) struct BoundaryContext<'a> {
    pub(in crate::game) pack: &'a crate::CardPack,
    pub(in crate::game) rules: &'a CharacteristicRules,
    pub(in crate::game) queries: crate::game::query_environment::RulesEnvironment<'a>,
    pub(in crate::game) observed_triggers: &'a mut Vec<super::triggers::ObservedTrigger>,
    pub(in crate::game) source: RulesSource,
    pub(in crate::game) deferred_life_losses: Option<Vec<super::spectacle::LifeLoss>>,
    pub(in crate::game) control_changes: Option<super::control_continuity::Pending>,
    pub(in crate::game) lifelink: Vec<super::damage_life_gain::PlannedLifelink>,
    /// The player whose draw step the next committed draw opens.
    pub(in crate::game) opened_draw_step: Option<PlayerId>,
    pub(in crate::game) creations: created_together::Creations,
    /// Each permanent that the cost of a mana activation of this commit can
    /// tap, with the number of that activation, from 1.
    pub(in crate::game) tap_payers: Vec<(vizier_core::ObjectId, usize)>,
}

fn observe_life_change_event(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<(), EngineFault> {
    let MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    } = &event.kind
    else {
        return Ok(());
    };
    boundary_work::observe_life_change(
        state,
        context,
        *game,
        *player,
        *before,
        *after,
        event.sequence,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StateBasedContinuation {
    parent: EventSeq,
    observed_through: Option<EventSeq>,
    completed_iterations: u64,
}

#[cfg(test)]
type StateBasedProgress = vizier_engine::state_based::StateBasedProgress<StateBasedContinuation>;

pub(super) fn boundary_event(
    state: &MagicState,
    source: RulesSource,
    cause: CauseRef,
    parent: Option<EventSeq>,
    mut kind: MagicEventKind,
) -> CommittedEvent {
    // Completion is planned with the other state-based mutations. Bind its
    // event identity after preceding mutations and their consequences commit.
    if let MagicEventKind::GameInstanceStatusChanged {
        after:
            crate::state::GameInstanceStatus::Complete { event, .. }
            | crate::state::GameInstanceStatus::Retired { event },
        ..
    } = &mut kind
    {
        *event = state.next_event;
    }
    let visibility = match &kind {
        MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_) => VisibilityScope::Private,
        MagicEventKind::ObjectKnowledgeGranted { viewer, .. } => {
            VisibilityScope::Players(vec![*viewer])
        }
        MagicEventKind::FaceStateChanged { after, .. } if after.face_down.is_some() => {
            VisibilityScope::Private
        }
        _ => VisibilityScope::Public,
    };
    CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source,
            cause,
            parent,
            transaction: state.next_transaction,
        },
        visibility,
        kind,
    }
}

fn ensure_boundary_proposal_resolved(
    transaction: &EventTransaction<'_>,
    context: &BoundaryContext<'_>,
    kind: &MagicEventKind,
) -> Result<(), EngineFault> {
    let state = transaction.state();
    if !transaction.validates_indexes() && state.effects().is_empty() {
        return Ok(());
    }
    let consumed = if matches!(kind, MagicEventKind::DamageDealt(_)) {
        super::damage_interception_policy::inapplicable_proposals(state, context.queries, kind)?
    } else {
        std::collections::BTreeSet::new()
    };
    if transaction.validates_indexes() {
        crate::state::ensure_event_proposal_resolved_checked(state, kind, &consumed)
    } else {
        ensure_event_proposal_resolved(state, kind, &consumed)
    }
    .map_err(|_| EngineFault::Proposal)
}

fn may_be_forbidden_change(kind: &MagicEventKind) -> bool {
    match kind {
        MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. } => true,
        MagicEventKind::PermanentChanged { before, after, .. } => before.tapped && !after.tapped,
        MagicEventKind::DamageDealt(damage) => damage
            .assignments
            .iter()
            .any(|assignment| assignment.infect.is_some()),
        MagicEventKind::ZoneChanged(batch) => batch.transitions.iter().any(|transition| {
            transition.successors.iter().any(|successor| {
                matches!(successor.object.role, ObjectRole::Permanent(_))
                    && !successor.object.counters.is_empty()
            })
        }),
        MagicEventKind::ObjectCreated { object, .. } => {
            matches!(object.role, ObjectRole::Permanent(_)) && !object.counters.is_empty()
        }
        _ => false,
    }
}

fn has_player_departure(kinds: &[MagicEventKind]) -> bool {
    kinds.iter().any(|event| {
        matches!(
            event,
            MagicEventKind::ParticipationChanged {
                before: crate::state::PlayerParticipation::Playing,
                after,
                ..
            } if !matches!(after, crate::state::PlayerParticipation::Playing)
        )
    })
}

pub(in crate::game) fn stage_boundary_events(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    kinds: Vec<MagicEventKind>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    stage_boundary_events_with_buffer(transaction, context, cause, parent, kinds, Vec::new(), None)
}

#[cold]
#[inline(never)]
fn admit_rare_boundary_event(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    kind: &mut MagicEventKind,
) -> Result<bool, EngineFault> {
    if matches!(
        kind,
        MagicEventKind::LifeChanged { before, after, .. } if after != before
    ) && !life_gain_allowed(state, context.queries, kind)?
    {
        return Ok(false);
    }
    if may_be_forbidden_change(kind)
        && !super::forbidden_change::admit(state, context.queries, kind)?
    {
        return Ok(false);
    }
    Ok(true)
}

#[inline]
fn prepare_boundary_kind(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    counting: Option<&mut super::counted_replacement::Staging>,
    kind: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    if matches!(
        kind,
        MagicEventKind::PlayerDesignationsChanged { .. }
            | MagicEventKind::ObjectCounterChanged { .. }
            | MagicEventKind::ObjectCreated { .. }
    ) {
        prepare_rare_boundary_kind(state, context, kind)?;
    }
    if let Some(counting) = counting {
        counting.apply(state, context.queries, kind)?;
    }
    // A limited placement also limits the number after replacements.
    if matches!(
        &*kind,
        MagicEventKind::ObjectCounterChanged { before, after, .. } if after > before
    ) {
        super::counter_limit::hold(state, context.queries, kind)?;
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn prepare_rare_boundary_kind(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    kind: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    if matches!(kind, MagicEventKind::PlayerDesignationsChanged { .. }) {
        super::ability_resolutions::keep_concurrent_records(state, kind);
    }
    if matches!(kind, MagicEventKind::ObjectCounterChanged { by: None, .. }) {
        super::counter_actor::record(state, context, kind)?;
    }
    if let MagicEventKind::ObjectCreated { object, .. } = kind {
        super::conjured_card::seal_creation(object, state.next_event);
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn observe_rare_boundary_event(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    events: &[CommittedEvent],
    has_ward_or_target: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if let MagicEventKind::RegenerationShieldUsed { before, .. } = &event.kind {
        observe_regeneration_reflexive(transaction.state(), context, before, event.sequence)?;
    }
    if matches!(event.kind, MagicEventKind::LifeChanged { .. })
        && (context.pack.has_life_change_triggers()
            || !transaction.state().effects().is_empty()
            || life_change_magnitude_overflows(&event.kind))
    {
        observe_life_change_event(transaction.state(), context, event)?;
    }
    let tap_removals = if matches!(event.kind, MagicEventKind::PermanentChanged { .. })
        && (context.pack.has_permanent_tap_triggers() || !transaction.state().effects().is_empty())
    {
        boundary_work::observe_permanent_tap(transaction.state(), context, event)?
    } else {
        Vec::new()
    };
    if let MagicEventKind::TurnUsageChanged { before, .. } = &event.kind
        && super::land_play_triggers::needs_observation(context.pack, before, None)
    {
        boundary_work::observe_land_play(transaction.state(), context, event, events)?;
    }
    if has_ward_or_target
        && matches!(
            event.kind,
            MagicEventKind::ZoneChanged(_)
                | MagicEventKind::ObjectCreated { .. }
                | MagicEventKind::StackChoicesChanged { .. }
        )
    {
        boundary_work::observe_becomes_target(transaction.state(), context, event)?;
    }
    Ok(tap_removals)
}

fn may_need_rare_boundary_admission(kind: &MagicEventKind) -> bool {
    matches!(
        kind,
        MagicEventKind::LifeChanged { before, after, .. } if after != before
    ) || may_be_forbidden_change(kind)
}

/// A life change can overflow even if nobody watches its magnitude.
fn life_change_magnitude_overflows(kind: &MagicEventKind) -> bool {
    let MagicEventKind::LifeChanged { before, after, .. } = kind else {
        return false;
    };
    match before.cmp(after) {
        std::cmp::Ordering::Greater => before.checked_sub(*after).is_err(),
        std::cmp::Ordering::Less => after.checked_sub(*before).is_err(),
        std::cmp::Ordering::Equal => false,
    }
}

fn may_need_rare_boundary_observation(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    kind: &MagicEventKind,
    has_ward_or_target: bool,
) -> bool {
    use crate::state::battlefield_trigger_bits as tb;
    let trigger_mask = if state.instances.len() == 1 && !crate::state::verifying_memos() {
        state.battlefield_trigger_mask(
            state.active_game_id(),
            context.pack.catalog(),
            context.rules,
        )
    } else {
        None
    };
    match kind {
        MagicEventKind::RegenerationShieldUsed { .. } => true,
        MagicEventKind::LifeChanged { .. } => {
            if life_change_magnitude_overflows(kind) {
                return true;
            }
            if !context.pack.has_life_change_triggers() && state.effects().is_empty() {
                return false;
            }
            trigger_mask.is_none_or(|mask| mask & (tb::LIFE_CHANGE | tb::OTHER) != 0)
        }
        MagicEventKind::PermanentChanged { .. } => {
            if !context.pack.has_permanent_tap_triggers() && state.effects().is_empty() {
                return false;
            }
            trigger_mask.is_none_or(|mask| mask & (tb::PERMANENT_TAP | tb::OTHER) != 0)
        }
        MagicEventKind::TurnUsageChanged { before, .. } => {
            super::land_play_triggers::needs_observation(context.pack, before, trigger_mask)
        }
        MagicEventKind::ZoneChanged(_)
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::StackChoicesChanged { .. } => {
            has_ward_or_target
                && trigger_mask.is_none_or(|mask| mask & (tb::WARD_OR_TARGET | tb::OTHER) != 0)
        }
        _ => false,
    }
}

fn phasing_departure_markers(
    state: &MagicState,
    kind: &MagicEventKind,
) -> Vec<crate::state::EffectId> {
    if state.effects().is_empty() {
        return Vec::new();
    }
    match kind {
        MagicEventKind::ZoneChanged(batch) | MagicEventKind::CardsDrawn { cards: batch, .. } => {
            super::phasing::source_departure_markers(state, batch)
        }
        _ => Vec::new(),
    }
}

// A stable battlefield rules out trigger work, but taps, casts,
// combat and turn steps can still supply public history.
fn isolated_history(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !matches!(
        event.kind,
        MagicEventKind::PermanentChanged { .. }
            | MagicEventKind::TurnUsageChanged { .. }
            | MagicEventKind::CombatChanged { .. }
            | MagicEventKind::TurnChanged { .. }
    ) {
        return Ok(Vec::new());
    }
    super::turn_history::record(
        state,
        context.pack,
        context.rules,
        (&event.kind, &super::turn_history::Excess::new()),
        event.provenance.source == RulesSource::Rule(super::puzzle::SETUP_RULE),
    )
}

fn stage_event_history(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    (next_cause, next_parent): (&mut CauseRef, &mut Option<EventSeq>),
    history: Vec<MagicEventKind>,
    events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    for marker in history {
        let (event, retirements, last) =
            stage_history_marker(transaction, context, *next_cause, *next_parent, marker)?;
        *next_parent = Some(last);
        *next_cause = CauseRef::Event(last);
        events.push(event);
        events.extend(retirements);
    }
    Ok(())
}

#[inline(never)]
fn stage_event_history_and_followups(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    (next_cause, next_parent): (&mut CauseRef, &mut Option<EventSeq>),
    history: Vec<MagicEventKind>,
    (gains, cast_usage): (Vec<MagicEventKind>, Option<MagicEventKind>),
    (observed, remaining, events): (
        usize,
        &mut VecDeque<MagicEventKind>,
        &mut Vec<CommittedEvent>,
    ),
) -> Result<(), EngineFault> {
    stage_event_history(
        transaction,
        context,
        (next_cause, next_parent),
        history,
        events,
    )?;
    if context.observed_triggers.len() > observed {
        super::trigger_condition::event::retain_boundary(transaction.state(), context, observed)?;
        if context.pack.has_final_chapter_observers() {
            super::saga::retain_chapter_observations(
                transaction.state(),
                context.queries,
                context.observed_triggers,
                observed,
            )?;
            let observers_start = context.observed_triggers.len();
            super::saga::collect_final_chapter_observers(
                transaction.state(),
                context.queries,
                context.observed_triggers,
                observed,
            )?;
            if context.observed_triggers.len() > observers_start {
                let query = context
                    .queries
                    .for_flow(
                        transaction.state(),
                        transaction.state().active_flow_address(),
                    )
                    .map_err(|_| EngineFault::ZoneTriggerRegion)?;
                // A chapter ability triggering is not the lore-counter event
                // that originally made it trigger. It supplies no zone, cast,
                // attack, draw, or life-gain cause to another trigger.
                super::trigger_rule::apply_caused(
                    query,
                    context.observed_triggers,
                    observers_start,
                    &[],
                )?;
                super::trigger_condition::event::retain_boundary(
                    transaction.state(),
                    context,
                    observers_start,
                )?;
                super::trigger_condition::retain_matching(
                    transaction.state(),
                    context.queries,
                    context.observed_triggers,
                    observers_start,
                    |_| true,
                )?;
            }
        }
    }
    for gain in gains.into_iter().rev() {
        remaining.push_front(gain);
    }
    if let Some(usage) = cast_usage {
        remaining.push_front(usage);
    }
    if remaining.is_empty()
        && context.pack.bound_keywords != [None; 2]
        && (transaction.validates_indexes()
            || !transaction.state().has_static_free_battlefield(
                transaction.state().active_game_id(),
                context.pack.catalog(),
                context.rules,
            ))
    {
        synchronize_day_night(transaction.state(), context, remaining)?;
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn merge_observed_event_group_triggers(
    context: &mut BoundaryContext<'_>,
    observed_before: usize,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    super::event_group_triggers::merge(context.observed_triggers, observed_before, |cause| {
        tap_payer(&context.tap_payers, events, cause)
    })
}

#[inline]
fn needs_combat_membership_check(state: &MagicState) -> bool {
    state.instances.len() > 1
        || state
            .active_flow_context()
            .is_ok_and(|flow| flow.flow().combat.is_some())
}

fn finish_entry_observations(
    state: &MagicState,
    counting: Option<&mut super::counted_replacement::Staging>,
    current: &MagicEventKind,
    remaining: &mut VecDeque<MagicEventKind>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    // A zone-change batch is one event. Consecutive token creations
    // share the same event boundary as their entry triggers (614.1c).
    if let Some(counting) = counting
        && (matches!(current, MagicEventKind::ZoneChanged(_))
            || (created_together::follows(Some(current))
                && !created_together::follows(remaining.front())))
    {
        counting.finish_entries(state, removals)?;
    }
    remove_after_creations(remaining, removals);
    Ok(())
}

/// Appends to an owned prefix. On failure the caller discards this command's
/// events; the transaction still owns recovery of all staged state changes.
fn stage_boundary_events_with_buffer(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    kinds: Vec<MagicEventKind>,
    mut events: Vec<CommittedEvent>,
    mut completed_cast: Option<vizier_core::ObjectId>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    if kinds.is_empty() {
        return Err(EngineFault::EmptyEventTransaction);
    }
    // A prepared event group can contain later writes to the same permanent.
    // Hold observer writes until that group has staged every original event.
    let owns_control_changes = context.control_changes.is_none();
    if owns_control_changes {
        context.control_changes = Some(super::control_continuity::Pending::new());
    }
    let combat_games = if needs_combat_membership_check(transaction.state()) {
        super::combat_membership::affected_games(transaction.state(), &kinds)
    } else {
        smallvec::SmallVec::new()
    };
    let departures = if has_player_departure(&kinds) {
        super::player_departure::departures(&kinds)
    } else {
        std::collections::BTreeMap::new()
    };
    if events.capacity() == 0 {
        events.reserve_exact(kinds.len());
    } else {
        events.reserve(kinds.len());
    }
    let mut next_parent = parent;
    let mut next_cause = cause;
    let mut remaining = VecDeque::from(kinds);
    let mut state_based_removals = Vec::new();
    let observed_before = context.observed_triggers.len();
    let has_day_night_init = context.pack.has_day_night_init();
    let has_count_rules = context.pack.has_count_rules();
    let has_ward_or_target = context.pack.has_ward_or_target_triggers();
    let mut counting = has_count_rules.then(super::counted_replacement::Staging::default);
    while let Some(mut kind) = if has_day_night_init {
        super::day_night_abilities::next_boundary_event(
            transaction.state(),
            context.pack,
            &mut remaining,
        )
    } else {
        remaining.pop_front()
    } {
        if may_need_rare_boundary_admission(&kind)
            && !admit_rare_boundary_event(transaction.state(), context, &mut kind)?
        {
            continue;
        }
        let event_source = context.source.clone();
        let phasing_markers = phasing_departure_markers(transaction.state(), &kind);
        let span_proposal = crate::state::profile::span("stage_proposal");
        ensure_boundary_proposal_resolved(transaction, context, &kind)?;
        drop(span_proposal);
        prepare_boundary_kind(transaction.state(), context, counting.as_mut(), &mut kind)?;
        // The event does not keep the excess of its damage, so a watch of it
        // takes this reading of the state before the damage (rule 120.10).
        let (excess, lifelink, removals) = if let MagicEventKind::DamageDealt(damage) = &mut kind {
            prepare_damage_event(transaction.state(), context, damage)?
        } else {
            (
                std::collections::BTreeMap::new(),
                super::damage_life_gain::Gains::new(),
                Vec::new(),
            )
        };
        let event = boundary_event(
            transaction.state(),
            event_source,
            next_cause,
            next_parent,
            kind,
        );
        let observed = context.observed_triggers.len();
        if boundary_work::stage_isolated_update(
            transaction,
            context,
            &event,
            &mut remaining,
            &events,
        )? {
            next_parent = Some(event.sequence);
            next_cause = CauseRef::Event(event.sequence);
            let history = isolated_history(transaction.state(), context, &event)?;
            events.push(event);
            stage_event_history(
                transaction,
                context,
                (&mut next_cause, &mut next_parent),
                history,
                &mut events,
            )?;
            continue;
        }
        let mut departure_limits =
            zone_triggers::snapshot_departure_limits(transaction, context, &event)?;
        let span_apply = crate::state::profile::span("stage_apply");
        let mut controller_retirements =
            boundary_work::stage_with_controller_change_watch(transaction, context, &event)?;
        drop(span_apply);
        let _span_observe = crate::state::profile::span("stage_observe");
        if let MagicEventKind::DamageDealt(damage) = &event.kind {
            stage_damage_event_observations(
                transaction,
                context,
                damage,
                &excess,
                event.sequence,
                &mut controller_retirements,
            )?;
        }
        let inherent = inherent_events(transaction.state(), context, &event)?;
        for mutation in inherent.into_iter().rev() {
            remaining.push_front(mutation);
        }
        let mut observation_removals = if may_need_rare_boundary_observation(
            transaction.state(),
            context,
            &event.kind,
            has_ward_or_target,
        ) {
            observe_rare_boundary_event(transaction, context, &event, &events, has_ward_or_target)?
        } else {
            Vec::new()
        };
        finish_entry_observations(
            transaction.state(),
            counting.as_mut(),
            &event.kind,
            &mut remaining,
            &mut observation_removals,
        )?;
        let mut release_parent = Some(
            controller_retirements
                .last()
                .map_or(event.sequence, |last| last.sequence),
        );
        let mut release_cause = CauseRef::Event(release_parent.expect("staged event sequence"));
        let mut release_events = controller_retirements;
        if !observation_removals.is_empty() {
            stage_release_removals(
                transaction,
                context,
                &mut release_cause,
                &mut release_parent,
                observation_removals,
                &mut release_events,
            )?;
        }
        if !phasing_markers.is_empty() {
            stage_phasing_releases(
                transaction,
                context,
                &phasing_markers,
                &mut release_cause,
                &mut release_parent,
                &mut release_events,
            )?;
        }
        context.creations.another_follows = created_together::follows(remaining.front());
        let zone_removals = collect_boundary_zone_triggers(
            transaction,
            context,
            &event,
            &mut state_based_removals,
            &mut departure_limits,
            observed,
            &removals,
        )?;
        if !zone_removals.is_empty() {
            stage_release_removals(
                transaction,
                context,
                &mut release_cause,
                &mut release_parent,
                zone_removals,
                &mut release_events,
            )?;
        }
        if !context.observed_triggers.is_empty()
            && let MagicEventKind::ZoneChanged(batch)
            | MagicEventKind::CardsDrawn { cards: batch, .. } = &event.kind
        {
            super::trigger_reference::update_observed(context.observed_triggers, batch);
        }
        next_parent = release_parent;
        next_cause = release_cause;
        let gains = match &event.kind {
            MagicEventKind::DamageDealt(_) if !lifelink.is_empty() => {
                super::damage_life_gain::events(transaction.state(), context.queries, &lifelink)?
            }
            _ => Vec::new(),
        };
        // Record history after the event's consequences have updated state.
        let history = super::turn_history::record(
            transaction.state(),
            context.pack,
            context.rules,
            (&event.kind, &excess),
            event.provenance.source == RulesSource::Rule(super::puzzle::SETUP_RULE),
        )?;
        let cast_usage = if let MagicEventKind::ZoneChanged(batch) = &event.kind
            && let Some(card) = completed_cast.take()
        {
            super::cast_origin::recorded_cast(transaction.state(), context.queries, batch, card)?
        } else {
            None
        };
        events.push(event);
        events.extend(release_events);
        stage_event_history_and_followups(
            transaction,
            context,
            (&mut next_cause, &mut next_parent),
            history,
            (gains, cast_usage),
            (observed, &mut remaining, &mut events),
        )?;
    }
    stage_group_consequences(
        transaction,
        context,
        (next_cause, next_parent),
        (&departures, &combat_games, owns_control_changes),
        &mut events,
    )?;
    finish_group_triggers(
        transaction,
        context,
        state_based_removals,
        observed_before,
        &events,
    )?;
    Ok(events)
}

/// Collect deferred counter removals and merge triggers after group consequences.
fn finish_group_triggers(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    state_based_removals: Vec<super::counter_removal_trigger::LastRemoval>,
    observed_before: usize,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    if !state_based_removals.is_empty() {
        collect_state_based_counter_removals(transaction, context, state_based_removals)?;
    }
    if context.observed_triggers.len() > observed_before + 1 {
        merge_observed_event_group_triggers(context, observed_before, events)?;
    }
    Ok(())
}

type PreparedDamageEvent = (
    std::collections::BTreeMap<vizier_core::ObjectId, i64>,
    super::damage_life_gain::Gains,
    Vec<super::counter_placement_triggers::Placement>,
);

#[cold]
#[inline(never)]
fn prepare_damage_event(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    damage: &mut crate::state::DamageEvent,
) -> Result<PreparedDamageEvent, EngineFault> {
    let query = context.queries.query(state);
    let lifelink = if !context.lifelink.is_empty() || context.pack.has_lifelink() {
        super::damage_life_gain::gains_of(query, &mut context.lifelink, damage)?
    } else {
        Vec::new()
    };
    super::damage_life_loss::record(query, damage, &lifelink)?;
    let excess = if context.pack.watches_excess_damage() {
        super::damage_triggers::excess_before(query, damage)?
    } else {
        std::collections::BTreeMap::new()
    };
    let removals = if context.pack.watches_counter_placement() {
        super::counter_placement_triggers::removed_by_damage(query, damage)
    } else {
        Vec::new()
    };
    Ok((excess, lifelink, removals))
}

/// The number of the mana activation whose cost tapped the permanent of this
/// event, or 0 for a tap that no mana activation paid. Each mana ability is an
/// event of its own (rules 605.3b and 603.2c).
fn tap_payer(
    payers: &[(vizier_core::ObjectId, usize)],
    events: &[CommittedEvent],
    cause: vizier_core::EventSeq,
) -> usize {
    if payers.is_empty() {
        return 0;
    }
    let tapped = events
        .iter()
        .find(|event| event.sequence == cause)
        .and_then(|event| match &event.kind {
            MagicEventKind::PermanentChanged { object, .. } => Some(*object),
            _ => None,
        });
    payers
        .iter()
        .find(|(payer, _)| Some(*payer) == tapped)
        .map_or(0, |(_, number)| *number)
}

/// The consequences that wait for the whole group: players who leave, combat
/// membership and the held control changes.
#[inline(never)]
fn stage_group_consequences(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    (mut next_cause, mut next_parent): (CauseRef, Option<EventSeq>),
    (departures, combat_games, owns_control_changes): (
        &std::collections::BTreeMap<
            crate::state::GameInstanceId,
            std::collections::BTreeSet<PlayerId>,
        >,
        &[crate::state::GameInstanceId],
        bool,
    ),
    events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    if !departures.is_empty() {
        let departure_events = boundary_work::stage_player_departures(
            transaction,
            context,
            next_cause,
            next_parent,
            departures,
        )?;
        if let Some(last) = departure_events.last() {
            next_parent = Some(last.sequence);
            next_cause = CauseRef::Event(last.sequence);
        }
        events.extend(departure_events);
    }
    if !combat_games.is_empty()
        && combat_games.iter().any(|game| {
            transaction
                .state()
                .instances
                .get(*game)
                .is_some_and(|inst| inst.flows.iter().any(|(_, flow)| flow.combat.is_some()))
        })
    {
        events.extend(boundary_work::stage_combat_membership(
            transaction,
            context,
            next_cause,
            next_parent,
            combat_games,
        )?);
    }
    if owns_control_changes {
        if context
            .control_changes
            .as_ref()
            .is_some_and(|pending| !pending.is_empty())
        {
            boundary_work::flush_control_changes_after_events(
                transaction,
                context,
                next_cause,
                next_parent,
                events,
            )?;
        } else {
            context.control_changes = None;
        }
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn stage_damage_event_observations(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    damage: &crate::state::DamageEvent,
    excess: &std::collections::BTreeMap<vizier_core::ObjectId, i64>,
    sequence: EventSeq,
    controller_retirements: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    // This step also applies the count rules to the poison counters of
    // infect damage, which a match without a toxic card can deal.
    if context.pack.has_toxic() || damage.assignments.iter().any(|a| a.infect.is_some()) {
        let damage_parent = controller_retirements
            .last()
            .map_or(sequence, |last| last.sequence);
        controller_retirements.extend(damage_toxic::stage(
            transaction,
            context,
            damage,
            damage_parent,
        )?);
    }
    boundary_work::observe_damage(transaction.state(), context, damage, excess, sequence)
}

#[cold]
#[inline(never)]
fn observe_regeneration_reflexive(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    before: &crate::state::EffectState,
    sequence: EventSeq,
) -> Result<(), EngineFault> {
    super::regeneration_reflexive::observe(
        context.queries.query(state),
        before,
        sequence,
        context.observed_triggers,
    )
}

#[cold]
#[inline(never)]
fn synchronize_day_night(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    remaining: &mut VecDeque<MagicEventKind>,
) -> Result<(), EngineFault> {
    remaining.extend(super::day_night::synchronize(
        state,
        context.pack,
        context.rules,
    )?);
    Ok(())
}

#[cold]
#[inline(never)]
fn stage_phasing_releases(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    markers: &[crate::state::EffectId],
    release_cause: &mut CauseRef,
    release_parent: &mut Option<EventSeq>,
    release_events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    let mut mutations = super::phasing::release_mutations(transaction.state(), markers)?;
    super::phasing_prohibition::withhold_phase_ins(
        super::query::RulesQuery::new(transaction.state(), context.pack, context.rules),
        &mut mutations,
    )?;
    for mutation in mutations {
        ensure_boundary_proposal_resolved(transaction, context, &mutation)?;
        let release = boundary_event(
            transaction.state(),
            RulesSource::Rule(super::phasing::PHASING_RULE),
            *release_cause,
            *release_parent,
            mutation,
        );
        let controller_retirements =
            boundary_work::stage_with_controller_change_watch(transaction, context, &release)?;
        let release_removals =
            boundary_work::observe_permanent_tap(transaction.state(), context, &release)?;
        *release_parent = Some(
            controller_retirements
                .last()
                .map_or(release.sequence, |last| last.sequence),
        );
        *release_cause = CauseRef::Event(release_parent.expect("staged release sequence"));
        release_events.push(release);
        release_events.extend(controller_retirements);
        stage_release_removals(
            transaction,
            context,
            release_cause,
            release_parent,
            release_removals,
            release_events,
        )?;
    }
    Ok(())
}

/// A watch that has fired leaves after the effects that the same changes
/// create: their identities are allocated before the first change.
fn remove_after_creations(
    remaining: &mut VecDeque<MagicEventKind>,
    removals: &mut Vec<MagicEventKind>,
) {
    if removals.is_empty() {
        return;
    }
    let creation = |kind: &MagicEventKind| matches!(kind, MagicEventKind::EffectCreated(_));
    let Some(last) = remaining.iter().rposition(creation) else {
        return;
    };
    for (offset, removal) in removals.drain(..).enumerate() {
        remaining.insert(last + 1 + offset, removal);
    }
}

/// Stages an observation's removals after the release chain and advances the
/// chain past them.
fn stage_release_removals(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    release_cause: &mut CauseRef,
    release_parent: &mut Option<EventSeq>,
    removals: Vec<MagicEventKind>,
    release_events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    if removals.is_empty() {
        return Ok(());
    }
    let cleanup = boundary_work::stage_observation_removals(
        transaction,
        context,
        *release_cause,
        *release_parent,
        removals,
    )?;
    if let Some(last) = cleanup.last() {
        *release_parent = Some(last.sequence);
        *release_cause = CauseRef::Event(last.sequence);
    }
    release_events.extend(cleanup);
    Ok(())
}

fn may_have_inherent_events(state: &MagicState, event: &CommittedEvent) -> bool {
    if matches!(
        event.kind,
        MagicEventKind::KeywordActionPerformed {
            action: crate::state::PerformedKeywordAction::RollPlanarDie,
            ..
        }
    ) {
        return true;
    }
    if state.instances.len() != 1 {
        return true;
    }
    state.active_instance().players.values().any(|player| {
        player
            .designations
            .iter()
            .any(|d| d.kind != super::spectacle::ENTITLEMENT)
            || !player.counters.is_empty()
            || player.speed.value > 0
    })
}

fn inherent_events(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !may_have_inherent_events(state, event) {
        return Ok(Vec::new());
    }
    inherent_events_slow(state, context, event)
}

#[cold]
#[inline(never)]
fn inherent_events_slow(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut inherent = super::speed::after_event(state, context.pack, context.rules, event)?;
    inherent.extend(super::monarch::after_event(
        state,
        context.pack,
        context.rules,
        event,
        &inherent,
    )?);
    inherent.extend(super::ring::after_event(
        state,
        context.pack,
        context.rules,
        &inherent,
        event,
    )?);
    inherent.extend(super::initiative::after_event(
        state,
        context.pack,
        context.rules,
        event,
        &inherent,
    )?);
    inherent.extend(super::radiation::after_event(
        state,
        context.pack,
        context.rules,
        event,
        &inherent,
    )?);
    inherent.extend(super::planar_die::after_event(
        state,
        context.pack,
        context.rules,
        event,
        &inherent,
    )?);
    Ok(inherent)
}

fn stage_history_marker(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    marker: MagicEventKind,
) -> Result<(CommittedEvent, Vec<CommittedEvent>, EventSeq), EngineFault> {
    let event = boundary_event(
        transaction.state(),
        RulesSource::Rule(super::turn_history::RULES_HISTORY),
        cause,
        parent,
        marker,
    );
    if boundary_work::stage_isolated_history_marker(transaction, context, &event)? {
        let last = event.sequence;
        return Ok((event, Vec::new(), last));
    }
    let retirements =
        boundary_work::stage_with_controller_change_watch(transaction, context, &event)?;
    let last = retirements
        .last()
        .map_or(event.sequence, |value| value.sequence);
    Ok((event, retirements, last))
}

#[cfg(test)]
pub(crate) use crate::game::dungeon::tests as dungeon_tests;
#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "command_overflow_tests.rs"]
mod overflow_tests;

#[cfg(test)]
pub(crate) fn stage_dungeon_test_events(
    engine: &mut MagicEngine,
    mutations: Vec<MagicEventKind>,
) -> Vec<CommittedEvent> {
    let pack = engine.pack.clone();
    let rules = engine.characteristic_rules.clone();
    let mut observed = Vec::new();
    let mut context = crate::game::command::BoundaryContext {
        opened_draw_step: None,
        creations: created_together::Creations::default(),
        pack: &pack,
        rules: &rules,
        queries: crate::game::query_environment::RulesEnvironment::new(&pack, &rules, None),
        observed_triggers: &mut observed,
        source: RulesSource::Rule(crate::state::RuleTag(70149)),
        deferred_life_losses: None,
        control_changes: None,
        lifelink: Vec::new(),
        tap_payers: Vec::new(),
    };
    let mut transaction = EventTransaction::new(&mut engine.state, 256);
    let events = crate::game::command::stage_boundary_events(
        &mut transaction,
        &mut context,
        CauseRef::Command(ClientCommandId(1)),
        None,
        mutations,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "room triggers are queued before the SBA scan"
    );
    transaction.commit().unwrap();
    events
}
