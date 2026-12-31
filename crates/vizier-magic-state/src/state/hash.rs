#[path = "hash_upkeep_history.rs"]
mod upkeep_history;
use crate::state::hash_key::{SequenceClass, StateHasher};
use vizier_core::{
    ArenaSlotRef, CanonicalEncode, CanonicalHasher, DenseArena, GenerationalArena, Hash256,
};

use super::hash_entity::{
    hash_component, hash_duration, hash_effect, hash_entity_id, hash_last_known, hash_location,
    hash_mana_expiry, hash_mana_kind, hash_object, hash_object_id, hash_object_reference,
    hash_option_entity, hash_option_i64, hash_owner_binding, hash_record, hash_record_schema,
    hash_relation, hash_rules_source, hash_stack_choices, hash_typed_values,
};
use super::{
    AttackOrigin, BlockOrigin, BlockStatus, BoundaryStage, CombatDamageRecipient, CombatStage,
    DamageStepKind, DecisionAuthority, DefenderRef, EndReason, ExecutionState, FlowAddress,
    FlowStatus, GameFlowState, GameInstanceState, GameInstanceStatus, KnowledgeMask, MagicState,
    MatchHeader, MatchStatus, ObjectReference, ParticipantState, PhaseKind, PlayerParticipation,
    PlayerState, PriorityState, RegionContainerKind, RegionOrder, RegionScope, RegionState,
    ScheduledPart, StepKind, TeamParticipation, VisibilityPolicy, WinLossDraw, ZoneKind,
};

#[path = "hash_execution.rs"]
mod execution;
#[path = "hash_game_history.rs"]
mod game_history;
#[path = "hash_rules_history.rs"]
mod rules_history;

pub(super) use execution::*;
#[cfg(feature = "test-support")]
pub use game_history::hash_instance_record;
pub(super) use game_history::hash_instance_record_with_day_night;
pub(super) use rules_history::{hash_history_facts, hash_rules_history};

impl MagicState {
    #[must_use]
    pub fn canonical_hash(&self) -> Hash256 {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_canonical_hash();
        super::IncrementalStateHash::from_state(self).root()
    }

    #[doc(hidden)]
    #[must_use]
    pub fn legacy_flat_hash(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-mtg-complete-state-v10");
        self.encode_canonical(&mut hash);
        hash.finish()
    }
}

impl CanonicalEncode for MagicState {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_match_header(hash, &self.header);
        hash_participants(hash, &self.participants);
        hash.u32(self.root_game.index());
        hash_len(hash, self.instances.records().len());
        for record in self.instances.records().values() {
            hash_instance_record_with_day_night(hash, record, true);
        }
        hash_len_and_values(
            hash,
            self.components.len(),
            self.components.values(),
            hash_component,
        );
        hash_dense_arena(hash, &self.owner_bindings, hash_owner_binding);
        hash_generational_slots(
            hash,
            self.objects().slots(),
            self.object_directory.free_stack(),
            hash_object,
        );
        hash_generational_slots(
            hash,
            self.effects().slots(),
            self.effect_directory.free_stack(),
            hash_effect,
        );
        hash_generational_slots(
            hash,
            self.relations().slots(),
            self.relation_directory.free_stack(),
            hash_relation,
        );
        hash_len_and_values(
            hash,
            self.last_known.len(),
            self.last_known.values(),
            hash_last_known,
        );
        hash_len(hash, self.record_schemas.len());
        for (id, schema) in self.record_schemas.iter() {
            hash.u32(id.0);
            hash_record_schema(hash, schema);
        }
        hash_records(hash, self.records());
        hash_scheduler(hash, &self.scheduler);
        hash.u64(self.revision.0);
        hash.u64(self.next_event.0);
        hash.u64(self.next_transaction.0);
        hash.u64(self.next_timestamp.0);
        hash.u64(self.next_trigger.0);
        self.rng.encode_canonical(hash);
        hash.hash(self.event_chain_hash);
        hash_match_status(hash, &self.status);
    }
}

pub(super) fn hash_match_header<H: StateHasher>(hash: &mut H, value: &MatchHeader) {
    hash.bytes(&value.match_id.0);
    hash.u32(value.root_game.index());
    hash.hash(value.engine_build);
    hash.hash(value.ruleset_hash);
    hash.hash(value.cardpack_hash);
    hash.hash(value.format_hash);
    hash_len(hash, value.extension_hashes.len());
    for extension in &value.extension_hashes {
        hash.hash(*extension);
    }
    hash.value(&value.rng_algorithm);
    hash.u32(value.state_codec_version.0);
    hash.u32(value.event_codec_version.0);
    hash.u32(value.state_hash_profile);
}

pub(super) fn hash_participants<H: StateHasher>(hash: &mut H, value: &ParticipantState) {
    hash_len(hash, value.seats.len());
    for seat in &value.seats {
        hash.u32(seat.seat.0);
        hash.u32(seat.player.0);
    }
}

pub fn hash_dense_arena<H: StateHasher, K, T>(
    hash: &mut H,
    arena: &DenseArena<K, T>,
    mut hash_value: impl FnMut(&mut H, &T),
) {
    hash_len(hash, arena.len());
    for value in arena.values() {
        hash_value(hash, value);
    }
}

pub fn hash_len_and_values<'a, H: StateHasher, T: 'a>(
    hash: &mut H,
    len: usize,
    values: impl IntoIterator<Item = &'a T>,
    mut hash_value: impl FnMut(&mut H, &T),
) {
    hash_len(hash, len);
    for value in values {
        hash_value(hash, value);
    }
}

pub fn hash_records<H: StateHasher>(hash: &mut H, records: super::GameRecords<'_>) {
    hash_len(hash, records.len());
    for record in records.values() {
        hash_record(hash, record);
    }
}

pub fn hash_generational_arena<H: StateHasher, K, T>(
    hash: &mut H,
    arena: &GenerationalArena<K, T>,
    hash_value: fn(&mut H, &T),
) {
    hash_generational_slots(hash, arena.slots(), arena.free_stack(), hash_value);
}

pub fn hash_generational_slots<'a, H: StateHasher, T: 'a>(
    hash: &mut H,
    slots: impl ExactSizeIterator<Item = ArenaSlotRef<'a, T>>,
    free_stack: &[u32],
    hash_value: fn(&mut H, &T),
) {
    hash_len(hash, slots.len());
    for slot in slots {
        match slot {
            ArenaSlotRef::Vacant { generation } => {
                hash.tag(0);
                hash.u32(generation);
            }
            ArenaSlotRef::Occupied { generation, value } => {
                hash.tag(1);
                hash.u32(generation);
                hash_value(hash, value);
            }
        }
    }
    hash_len(hash, free_stack.len());
    for free in free_stack {
        hash.u32(*free);
    }
}

pub fn hash_instance<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    hash_instance_with_day_night(hash, value, true);
}

pub(super) fn hash_instance_with_day_night<H: StateHasher>(
    hash: &mut H,
    value: &GameInstanceState,
    day_night: bool,
) {
    hash.u32(value.id.index());
    match &value.parent {
        Some(parent) => {
            hash.tag(1);
            hash.u32(parent.game.index());
            hash_entity_id(hash, parent.flow.slot, parent.flow.generation);
            hash.sequence(SequenceClass::Continuation, parent.continuation.0);
        }
        None => hash.tag(0),
    }
    hash_game_status(hash, &value.status);
    if day_night {
        hash.tag(value.day_night as u8);
    }
    hash_instance_players(hash, value);
    hash_instance_teams(hash, value);
    hash_player_ids(hash, &value.player_ring);
    hash_len(hash, value.team_ring.len());
    for team in &value.team_ring {
        hash.u32(team.0);
    }
    hash_authority(hash, &value.decision_authority);
    hash_dense_arena(hash, &value.regions, hash_region);
    hash_instance_flows(hash, value);
    hash_designation_values(hash, &value.designations);
    hash_knowledge(hash, &value.knowledge);
    hash_execution(hash, &value.execution);
    hash_rules_history(hash, &value.rules_history);
    hash_instance_commander_and_dungeons(hash, value);
}

pub(super) fn hash_instance_meta<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    hash.u32(value.id.index());
    match &value.parent {
        Some(parent) => {
            hash.tag(1);
            hash.u32(parent.game.index());
            hash_entity_id(hash, parent.flow.slot, parent.flow.generation);
            hash.sequence(SequenceClass::Continuation, parent.continuation.0);
        }
        None => hash.tag(0),
    }
    hash_game_status(hash, &value.status);
    hash.tag(value.day_night as u8);
    hash_instance_teams(hash, value);
    hash_player_ids(hash, &value.player_ring);
    hash_len(hash, value.team_ring.len());
    for team in &value.team_ring {
        hash.u32(team.0);
    }
    hash_authority(hash, &value.decision_authority);
    hash_designation_values(hash, &value.designations);
    hash_instance_commander_and_dungeons(hash, value);
}

pub(super) fn hash_instance_players<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    hash_len(hash, value.players.len());
    for (id, player) in &value.players {
        hash.u32(id.0);
        hash_player(hash, player);
    }
}

pub(super) fn hash_instance_flows<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    hash_generational_arena(hash, &value.flows, hash_flow);
}

fn hash_instance_teams<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    hash_len(hash, value.teams.len());
    for (id, team) in &value.teams {
        hash.u32(id.0);
        hash.u32(team.id.0);
        hash_player_ids(hash, &team.members);
        hash_team_participation(hash, &team.participation);
        hash_option_i64(
            hash,
            team.starting_shared_life.map(vizier_core::CheckedI64::get),
        );
        hash_option_i64(hash, team.shared_life.map(vizier_core::CheckedI64::get));
        hash_counter_bag(hash, &team.counters);
        hash_designation_values(hash, &team.designations);
    }
}

fn hash_instance_commander_and_dungeons<H: StateHasher>(hash: &mut H, value: &GameInstanceState) {
    let commander = &value.commander_history;
    if !(commander.command_casts.is_empty() && commander.combat_damage.is_empty()) {
        hash.bytes(b"commander-history-v1");
        hash_len(hash, commander.command_casts.len());
        for ((component, caster), count) in &commander.command_casts {
            hash.u32(component.index());
            hash.u32(caster.0);
            hash.u32(*count);
        }
        hash_len(hash, commander.combat_damage.len());
        for ((component, recipient), amount) in &commander.combat_damage {
            hash.u32(component.index());
            hash.u32(recipient.0);
            hash.i64(amount.get());
        }
    }
    if !value.dungeons.is_empty() {
        hash.bytes(b"dungeon-progress-v1");
        hash.u64(value.dungeons.len() as u64);
        for (player, progress) in &value.dungeons {
            hash.u32(player.0);
            super::dungeon_progress::hash(hash, progress);
        }
    }
}

pub(super) fn hash_team_participation<H: StateHasher>(hash: &mut H, value: &TeamParticipation) {
    match value {
        TeamParticipation::Playing => hash.tag(0),
        TeamParticipation::Lost { event, reason } => {
            hash.tag(1);
            hash.event(*event);
            hash_end_reason(hash, *reason);
        }
        TeamParticipation::Left { event } => {
            hash.tag(2);
            hash.event(*event);
        }
    }
}

fn hash_player<H: StateHasher>(hash: &mut H, value: &PlayerState) {
    hash.u32(value.id.0);
    hash_participation(hash, &value.participation);
    hash.i64(value.starting_life.get());
    hash.i64(value.life.get());
    hash.tag(value.speed.value);
    hash.bool(value.speed.triggered_turn.is_some());
    if let Some(turn) = value.speed.triggered_turn {
        hash.u64(turn.0);
    }
    hash_counter_bag(hash, &value.counters);
    hash_designation_values(hash, &value.designations);
    hash.bool(value.unlimited_mana);
    // The pool is a sequence, not a multiset: a payment names the floating
    // mana it spends by its place in the pool, so two pools holding the
    // same units in another order give one choice two meanings.
    hash_len(hash, value.mana.len());
    for mana in &value.mana {
        hash_mana_kind(hash, mana.kind);
        hash.i64(mana.amount.get());
        hash_object_reference(hash, &mana.source);
        hash.event(mana.produced_by);
        hash_len(hash, mana.restrictions.len());
        for restriction in &mana.restrictions {
            hash.u32(restriction.0);
        }
        hash_len(hash, mana.riders.len());
        for rider in &mana.riders {
            hash.u32(rider.0);
        }
        hash.bool(mana.snow);
        hash_mana_expiry(hash, mana.expires);
        hash_mana_cast_restriction(hash, mana.cast_only.as_ref());
    }
    hash.u32(value.regions.library.index());
    hash.u32(value.regions.hand.index());
    hash.u32(value.regions.graveyard.index());
    hash_len(hash, value.outside_game.len());
    for component in &value.outside_game {
        hash.component(*component);
    }
    hash.u64(value.turn_usage.turn.0);
    hash.i64(value.turn_usage.lands_played.get());
    hash.i64(value.turn_usage.cards_drawn.get());
    hash.i64(value.turn_usage.spells_cast.get());
    upkeep_history::player(hash, value.turn_usage.previous_turn_spells_cast);
    if value.turn_usage.nonhand_spells_cast.get() != 0 {
        hash.bytes(b"vizier.player.nonhand-spells.v1");
        hash.i64(value.turn_usage.nonhand_spells_cast.get());
    }
    super::turn_usage::hash_qualified_casts(hash, &value.turn_usage.qualified_spells_cast);
    super::turn_usage::hash_draw_step(hash, value.turn_usage.drew_in_draw_step);
    super::turn_usage::hash_would_draw(hash, value.turn_usage.would_draw);
    hash.i64(value.turn_usage.attacks_declared.get());
    hash.u32(value.failed_draw_attempts);
    hash_opening_hand(hash, value.opening_hand);
}

pub(super) fn hash_mana_cast_restriction<H: StateHasher>(
    hash: &mut H,
    restriction: Option<&super::ManaCastRestriction>,
) {
    if let Some(restriction) = restriction {
        hash.bytes(b"vizier.mana.cast-only.v1");
        hash.bool(restriction.spell.is_some());
        if let Some(spell) = &restriction.spell {
            hash_object_reference(hash, spell);
        }
    }
}

pub(super) fn hash_opening_hand<H: StateHasher>(hash: &mut H, value: super::OpeningHandState) {
    hash.u32(value.starting_size);
    hash.u32(value.free_mulligans);
    hash.u32(value.mulligans_taken);
    hash.tag(match value.status {
        super::OpeningHandStatus::ChoosingStartingPlayer => 6,
        super::OpeningHandStatus::Deciding => 1,
        super::OpeningHandStatus::Kept => 2,
        super::OpeningHandStatus::MulliganDeclared => 3,
        super::OpeningHandStatus::Bottoming => 4,
        super::OpeningHandStatus::PregameFinished => 5,
    });
}

pub(super) fn hash_participation<H: StateHasher>(hash: &mut H, value: &PlayerParticipation) {
    match value {
        PlayerParticipation::Playing => hash.tag(1),
        PlayerParticipation::Lost { event, reason } => {
            hash.tag(2);
            hash.event(*event);
            hash_end_reason(hash, *reason);
        }
        PlayerParticipation::Conceded { event } => {
            hash.tag(3);
            hash.event(*event);
        }
        PlayerParticipation::Left { event } => {
            hash.tag(4);
            hash.event(*event);
        }
    }
}

fn hash_authority<H: StateHasher>(
    hash: &mut H,
    values: &std::collections::BTreeMap<vizier_core::PlayerId, DecisionAuthority>,
) {
    hash_len(hash, values.len());
    for (player, authority) in values {
        hash.u32(player.0);
        match authority {
            DecisionAuthority::SelfControlled => hash.tag(1),
            DecisionAuthority::ControlledBy { player, source } => {
                hash.tag(2);
                hash.u32(player.0);
                hash_object_reference(hash, source);
            }
        }
    }
}

pub(super) fn hash_region<H: StateHasher>(hash: &mut H, value: &RegionState) {
    hash.u32(value.id.index());
    hash_zone(hash, value.kind);
    hash_region_scope(hash, value.scope);
    hash_region_order(hash, value.order);
    hash_visibility(hash, value.visibility);
    hash_region_objects(hash, value.order, &value.loose_objects);
    hash_generational_arena(hash, &value.containers, |hash, container| {
        hash_entity_id(hash, container.id.slot, container.id.generation);
        hash.tag(match container.kind {
            RegionContainerKind::PlanarDeck => 1,
            RegionContainerKind::SchemeDeck => 2,
            RegionContainerKind::AttractionDeck => 3,
            RegionContainerKind::FaceDownGroup => 4,
            RegionContainerKind::Sprocket => 5,
        });
        hash_region_order(hash, container.order);
        hash_visibility(hash, container.visibility);
        hash_region_objects(hash, container.order, &container.objects);
        hash.sequence(SequenceClass::IdentityEpoch, container.identity_epoch);
    });
    hash.sequence(SequenceClass::IdentityEpoch, value.identity_epoch);
}

fn hash_flow<H: StateHasher>(hash: &mut H, value: &GameFlowState) {
    hash_entity_id(hash, value.id.slot, value.id.generation);
    hash_flow_status(hash, &value.status);
    hash_turn(hash, &value.turn);
    hash.u32(value.stack.region.index());
    match &value.stack.resolving {
        None => hash.tag(0),
        Some(ObjectReference::Live(object)) => {
            hash.tag(1);
            hash_object_id(hash, *object);
        }
        Some(ObjectReference::LastKnown(id)) => {
            hash.tag(2);
            hash.last_known(*id);
        }
    }
    hash.control_window_timestamp(value.stack.resolving_since, false);
    hash.bool(value.stack.resolving_draw_floor.is_some());
    if let Some(floor) = value.stack.resolving_draw_floor {
        hash.u32(floor);
    }
    if !value.stack.illegal_slots.is_empty() {
        hash.tag(1);
        hash_len(hash, value.stack.illegal_slots.len());
        value
            .stack
            .illegal_slots
            .iter()
            .for_each(|slot| hash.u32(*slot));
    }
    hash_priority(hash, &value.priority);
    hash_combat(hash, value.combat.as_deref());
    hash_len(hash, value.pending_triggers.len());
    for trigger in &value.pending_triggers {
        hash.sequence(SequenceClass::Trigger, trigger.id.0);
        super::speed::hash_origin(hash, &trigger.origin);
        hash.u32(trigger.controller.0);
        hash.event(trigger.caused_by);
        hash.tag(trigger.placement.tag());
        hash_typed_values(hash, &trigger.captured);
    }
    hash_len(hash, value.influence.players.len());
    for player in &value.influence.players {
        hash.u32(player.0);
    }
    hash_len(hash, value.influence.teams.len());
    for team in &value.influence.teams {
        hash.u32(team.0);
    }
    hash.u32(value.influence.policy.0);
    hash.sequence(SequenceClass::Revision, value.influence.captured_at.0);
}

pub(super) fn hash_turn<H: StateHasher>(hash: &mut H, value: &super::TurnMachineState) {
    hash.u64(value.turn.0);
    hash.u64(value.ordinal);
    hash.provenance_timestamp(value.started_at);
    hash_len(hash, value.player_turn_starts.len());
    for (player, started) in value.player_turn_starts.iter() {
        hash.u32(player.0);
        hash.provenance_timestamp(*started);
    }
    for starts in [
        &value.player_upkeep_starts,
        &value.previous_player_upkeep_starts,
    ] {
        hash_len(hash, starts.len());
        for (player, started) in starts.iter() {
            hash.u32(player.0);
            hash.provenance_timestamp(*started);
        }
    }
    hash.tag(match value.player {
        super::TurnPlayer::Active(_) => 1,
        super::TurnPlayer::Departed(_) => 2,
    });
    hash.u32(value.player.id().0);
    hash.u32(value.normal_turn_player.0);
    hash_phase(hash, value.phase);
    match value.step {
        Some(step) => {
            hash.tag(1);
            hash_step(hash, step);
        }
        None => hash.tag(0),
    }
    hash.u64(value.step_ordinal);
    hash.u32(value.cleanup_iteration);
    if let Some(schedule) = value.schedule() {
        hash_len(hash, schedule.upcoming_turns.len());
        for turn in &schedule.upcoming_turns {
            hash.u32(turn.player.0);
            hash_option_object_reference(hash, turn.source.as_ref());
            hash.provenance_timestamp(turn.created_at);
        }
        hash_len(hash, schedule.skipped.len());
        for part in &schedule.skipped {
            hash_scheduled_part(hash, *part);
        }
        hash_len(hash, schedule.extra_phases.len());
        for phase in &schedule.extra_phases {
            hash_phase(hash, phase.phase);
            hash_object_reference(hash, &phase.source);
            hash.provenance_timestamp(phase.created_at);
            // Written only when set, so that other states keep their hash.
            if phase.upkeep_only {
                hash.tag(1);
            }
        }
        // Written only when present, so that other states keep their hash.
        if schedule.resume_phase.is_some() || !schedule.pending_skips.is_empty() {
            match schedule.resume_phase {
                Some(phase) => {
                    hash.tag(1);
                    hash_phase(hash, phase);
                }
                None => hash.tag(0),
            }
            hash_len(hash, schedule.pending_skips.len());
            for (skip, count) in &schedule.pending_skips {
                hash.u32(skip.player.0);
                hash.tag(skip.part.tag());
                hash.u32(u32::from(*count));
            }
        }
        if schedule.phase_upkeep_only {
            hash.tag(1);
        }
        if value.past_second_main {
            hash.tag(4);
        }
        super::player_control::hash(hash, &schedule.controls);
        // Written only when present, so that other states keep their hash.
        if !schedule.turns_after_next.is_empty() {
            hash.tag(3);
            hash_len(hash, schedule.turns_after_next.len());
            for turn in &schedule.turns_after_next {
                hash.u32(turn.player.0);
                hash_option_object_reference(hash, turn.source.as_ref());
                hash.provenance_timestamp(turn.created_at);
            }
        }
    } else {
        hash_len(hash, 0);
        hash_len(hash, 0);
        hash_len(hash, 0);
        if value.past_second_main {
            hash.tag(4);
        }
    }
}

pub(super) fn hash_priority<H: StateHasher>(hash: &mut H, value: &PriorityState) {
    match value {
        PriorityState::Unavailable => hash.tag(0),
        PriorityState::TriggerPlacement { holder } => {
            hash.tag(2);
            hash.u32(holder.0);
        }
        PriorityState::Window {
            holder,
            started_with,
            passed,
            revision,
        } => {
            hash.tag(1);
            hash.u32(holder.0);
            hash.u32(started_with.0);
            hash_player_ids(hash, passed);
            hash.sequence(SequenceClass::Revision, revision.0);
        }
    }
}

pub(super) fn hash_combat<H: StateHasher>(hash: &mut H, value: Option<&super::CombatState>) {
    let Some(value) = value else {
        hash.tag(0);
        return;
    };
    hash.tag(1);
    hash.sequence(SequenceClass::Combat, value.id.0);
    hash.u32(value.phase_owner.0);
    hash_player_ids(hash, &value.attacking_players);
    hash_player_ids(hash, &value.defending_players);
    hash_len(hash, value.player_attacks.len());
    for (attacker, defender) in &value.player_attacks {
        hash.u32(attacker.0);
        hash.u32(defender.0);
    }
    hash.bool(value.had_attackers);
    hash.tag(match value.stage {
        CombatStage::Beginning => 1,
        // Some but not all defending players have declared blockers.
        CombatStage::AttackersDeclared if !value.declared_defenders.is_empty() => 6,
        CombatStage::AttackersDeclared => 2,
        CombatStage::BlockersDeclared => 3,
        CombatStage::Damage => 4,
        CombatStage::Complete => 5,
    });
    if !value.declared_defenders.is_empty() {
        hash_len(hash, value.declared_defenders.len());
        for player in &value.declared_defenders {
            hash.u32(player.0);
        }
    }
    hash_len(hash, value.attackers.len());
    for attacker in &value.attackers {
        hash_object_id(hash, attacker.attacker);
        hash.u32(attacker.controller.0);
        hash.tag(match attacker.origin {
            AttackOrigin::Declared => 1,
            AttackOrigin::PutAttacking => 2,
            AttackOrigin::EffectMadeAttacking => 3,
            AttackOrigin::PutAttackingStated => 4,
            AttackOrigin::PutAttackingSide => 5,
            AttackOrigin::Reselecting => 6,
        });
        hash_defender(hash, &attacker.declared_defender);
        match &attacker.current_defender {
            Some(defender) => {
                hash.tag(1);
                hash_defender(hash, defender);
            }
            None => hash.tag(0),
        }
        hash.u32(attacker.defending_player.0);
        hash.event(attacker.declared_at);
        match attacker.block_status {
            BlockStatus::Unblocked => hash.tag(0),
            BlockStatus::BecameBlocked { event } => {
                hash.tag(1);
                hash.event(event);
            }
        }
        match attacker.band {
            Some(band) => {
                hash.tag(1);
                hash.sequence(SequenceClass::Band, band.0);
            }
            None => hash.tag(0),
        }
        hash_len(hash, attacker.blockers_seen.len());
        for blocker in &attacker.blockers_seen {
            hash_object_reference(hash, blocker);
        }
    }
    hash_len(hash, value.blockers.len());
    for blocker in &value.blockers {
        hash_object_id(hash, blocker.blocker);
        hash.u32(blocker.controller.0);
        hash_object_ids(hash, &blocker.attackers);
        hash.tag(match blocker.origin {
            BlockOrigin::Declared => 1,
            BlockOrigin::PutBlocking => 2,
            BlockOrigin::EffectMadeBlocking => 3,
        });
        hash.event(blocker.declared_at);
    }
    let Some(damage) = &value.damage_step else {
        hash.tag(0);
        return;
    };
    hash.tag(1);
    let kind = match damage.kind {
        DamageStepKind::FirstStrike => 1,
        DamageStepKind::Regular => 2,
    };
    // Reserve a pair of distinct tags for each assignment phase.
    let phase_offset = match damage.assignment_phase {
        super::DamageAssignmentPhase::Combined => 0,
        super::DamageAssignmentPhase::Attackers => 2,
        super::DamageAssignmentPhase::Blockers => 4,
    };
    hash.tag(kind + phase_offset);
    hash.bool(damage.first_step_occurred);
    hash_object_ids(hash, &damage.first_step_non_strikers);
    hash_len(hash, damage.assignments.len());
    for assignment in &damage.assignments {
        hash_object_id(hash, assignment.source);
        hash_len(hash, assignment.recipients.len());
        for division in &assignment.recipients {
            match &division.recipient {
                CombatDamageRecipient::Object(object) => {
                    hash.tag(1);
                    hash_object_reference(hash, object);
                }
                CombatDamageRecipient::Defender(defender) => {
                    hash.tag(2);
                    hash_defender(hash, defender);
                }
            }
            hash.i64(division.amount.get());
        }
    }
}

pub(super) fn hash_defender<H: StateHasher>(hash: &mut H, value: &DefenderRef) {
    match value {
        DefenderRef::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        DefenderRef::Planeswalker(object) => {
            hash.tag(2);
            hash_object_reference(hash, object);
        }
        DefenderRef::Battle(object) => {
            hash.tag(3);
            hash_object_reference(hash, object);
        }
    }
}

pub(super) fn hash_knowledge<H: StateHasher>(hash: &mut H, value: &super::KnowledgeState) {
    hash_len(hash, value.viewers.len());
    for (viewer, knowledge) in &value.viewers {
        hash.u32(viewer.0);
        hash_len(hash, knowledge.controlled_player_grants.len());
        for grant in &knowledge.controlled_player_grants {
            hash_knowledge_grant_header(
                hash,
                grant.id,
                grant.game,
                &grant.source,
                grant.created_at,
                &grant.duration,
            );
            hash.u32(grant.player.0);
        }
        hash_len(hash, knowledge.object_grants.len());
        for grant in &knowledge.object_grants {
            hash_knowledge_grant_header(
                hash,
                grant.id,
                grant.game,
                &grant.source,
                grant.created_at,
                &grant.duration,
            );
            hash_object_id(hash, grant.object);
            hash_knowledge_mask(hash, grant.facts);
        }
        hash_len(hash, knowledge.component_grants.len());
        for grant in &knowledge.component_grants {
            hash_knowledge_grant_header(
                hash,
                grant.id,
                grant.game,
                &grant.source,
                grant.created_at,
                &grant.duration,
            );
            hash.component(grant.component);
            hash_knowledge_mask(hash, grant.facts);
        }
        hash_len(hash, knowledge.region_grants.len());
        for grant in &knowledge.region_grants {
            hash_knowledge_grant_header(
                hash,
                grant.id,
                grant.game,
                &grant.source,
                grant.created_at,
                &grant.duration,
            );
            hash.u32(grant.region.index());
            match grant.container {
                Some(container) => {
                    hash.tag(1);
                    hash_entity_id(hash, container.slot, container.generation);
                }
                None => hash.tag(0),
            }
            hash.sequence(SequenceClass::IdentityEpoch, grant.identity_epoch);
            hash_knowledge_mask(hash, grant.facts);
        }
    }
}

fn hash_knowledge_grant_header<H: StateHasher>(
    hash: &mut H,
    id: super::KnowledgeGrantId,
    game: super::GameInstanceId,
    source: &super::RulesSource,
    created_at: super::Timestamp,
    duration: &super::Duration,
) {
    hash.sequence(SequenceClass::KnowledgeGrant, id.0);
    hash.u32(game.index());
    hash_rules_source(hash, source);
    hash.provenance_timestamp(created_at);
    hash_duration(hash, duration);
}

pub(super) fn hash_game_status<H: StateHasher>(hash: &mut H, value: &GameInstanceStatus) {
    match value {
        GameInstanceStatus::Running => hash.tag(1),
        GameInstanceStatus::Retired { event } => {
            hash.tag(3);
            hash.event(*event);
        }
        GameInstanceStatus::Complete {
            event,
            outcomes,
            reason,
        } => {
            hash.tag(2);
            hash.event(*event);
            hash_outcomes(hash, outcomes);
            hash_end_reason(hash, *reason);
        }
    }
}

pub(super) fn hash_match_status<H: StateHasher>(hash: &mut H, value: &MatchStatus) {
    match value {
        MatchStatus::InProgress => hash.tag(1),
        MatchStatus::Ended {
            event,
            outcomes,
            reason,
        } => {
            hash.tag(2);
            hash.event(*event);
            hash_outcomes(hash, outcomes);
            hash_end_reason(hash, *reason);
        }
    }
}

fn hash_outcomes<H: StateHasher>(hash: &mut H, values: &[super::PlayerOutcome]) {
    hash_len(hash, values.len());
    for outcome in values {
        hash.u32(outcome.player.0);
        hash.tag(match outcome.result {
            WinLossDraw::Win => 1,
            WinLossDraw::Loss => 2,
            WinLossDraw::Draw => 3,
        });
    }
}

fn hash_end_reason<H: StateHasher>(hash: &mut H, value: EndReason) {
    match value {
        EndReason::LifeTotal => hash.tag(1),
        EndReason::EmptyLibrary => hash.tag(2),
        EndReason::Concession => hash.tag(3),
        EndReason::Rule(rule) => {
            hash.tag(4);
            hash.u32(rule.0);
        }
    }
}

fn hash_scheduled_part<H: StateHasher>(hash: &mut H, value: ScheduledPart) {
    match value {
        ScheduledPart::Turn(turn) => {
            hash.tag(1);
            hash.u64(turn.0);
        }
        ScheduledPart::Phase(phase) => {
            hash.tag(2);
            hash_phase(hash, phase);
        }
        ScheduledPart::Step(step) => {
            hash.tag(3);
            hash_step(hash, step);
        }
    }
}

fn hash_phase<H: StateHasher>(hash: &mut H, value: PhaseKind) {
    hash.tag(match value {
        PhaseKind::Beginning => 1,
        PhaseKind::PrecombatMain => 2,
        PhaseKind::Combat => 3,
        PhaseKind::PostcombatMain => 4,
        PhaseKind::Ending => 5,
    });
}

pub(super) fn hash_step<H: StateHasher>(hash: &mut H, value: StepKind) {
    hash.tag(match value {
        StepKind::Untap => 1,
        StepKind::Upkeep => 2,
        StepKind::Draw => 3,
        StepKind::BeginningOfCombat => 4,
        StepKind::DeclareAttackers => 5,
        StepKind::DeclareBlockers => 6,
        StepKind::FirstStrikeCombatDamage => 7,
        StepKind::CombatDamage => 8,
        StepKind::EndOfCombat => 9,
        StepKind::End => 10,
        StepKind::Cleanup => 11,
    });
}

fn hash_zone<H: StateHasher>(hash: &mut H, value: ZoneKind) {
    hash.tag(match value {
        ZoneKind::Library => 1,
        ZoneKind::Hand => 2,
        ZoneKind::Graveyard => 3,
        ZoneKind::Battlefield => 4,
        ZoneKind::Stack => 5,
        ZoneKind::Exile => 6,
        ZoneKind::Command => 7,
        ZoneKind::Ante => 8,
    });
}

fn hash_region_scope<H: StateHasher>(hash: &mut H, value: RegionScope) {
    match value {
        RegionScope::Shared => hash.tag(1),
        RegionScope::Player(player) => {
            hash.tag(2);
            hash.u32(player.0);
        }
        RegionScope::Team(team) => {
            hash.tag(3);
            hash.u32(team.0);
        }
        RegionScope::Flow(flow) => {
            hash.tag(4);
            hash_entity_id(hash, flow.slot, flow.generation);
        }
    }
}

fn hash_region_order<H: StateHasher>(hash: &mut H, value: RegionOrder) {
    hash.tag(match value {
        RegionOrder::Unordered => 1,
        RegionOrder::TopAtEnd => 2,
        RegionOrder::TopAtStart => 3,
        RegionOrder::Cyclic => 4,
    });
}

fn hash_visibility<H: StateHasher>(hash: &mut H, value: VisibilityPolicy) {
    hash.tag(match value {
        VisibilityPolicy::Public => 1,
        VisibilityPolicy::OwnerOnly => 2,
        VisibilityPolicy::Hidden => 3,
        VisibilityPolicy::TopPublic => 4,
    });
}

fn hash_counter_bag<H: StateHasher>(hash: &mut H, value: &super::CounterBag) {
    hash_len(hash, value.len());
    for (kind, count) in value {
        hash.u32(kind.0);
        hash.i64(count.get());
    }
}

pub(super) fn hash_designation_values<H: StateHasher>(
    hash: &mut H,
    values: &[super::DesignationState],
) {
    hash_len(hash, values.len());
    for value in values {
        hash.sequence(SequenceClass::Designation, value.id.0);
        hash.u32(value.kind.0);
        hash.u32(u32::from(value.slot));
        hash_typed_values(hash, std::slice::from_ref(&value.value));
        hash_rules_source(hash, &value.source);
        hash.provenance_timestamp(value.created_at);
        super::hash_entity::hash_duration(hash, &value.duration);
    }
}

fn hash_option_object_reference<H: StateHasher>(
    hash: &mut H,
    value: Option<&super::ObjectReference>,
) {
    match value {
        Some(value) => {
            hash.tag(1);
            hash_object_reference(hash, value);
        }
        None => hash.tag(0),
    }
}

/// The objects of a region: a multiset when the region has no order.
fn hash_region_objects<H: StateHasher>(
    hash: &mut H,
    order: RegionOrder,
    values: &[vizier_core::ObjectId],
) {
    hash_len(hash, values.len());
    if order == RegionOrder::Unordered {
        hash.begin_set();
    }
    for value in values {
        hash_object_id(hash, *value);
        if order == RegionOrder::Unordered {
            hash.next_item();
        }
    }
    if order == RegionOrder::Unordered {
        hash.end_set();
    }
}

fn hash_object_ids<H: StateHasher>(hash: &mut H, values: &[vizier_core::ObjectId]) {
    hash_len(hash, values.len());
    for value in values {
        hash_object_id(hash, *value);
    }
}

fn hash_player_ids<H: StateHasher>(hash: &mut H, values: &[vizier_core::PlayerId]) {
    hash_len(hash, values.len());
    for value in values {
        hash.u32(value.0);
    }
}

fn hash_knowledge_mask<H: StateHasher>(hash: &mut H, value: KnowledgeMask) {
    hash.u32(u32::from(value.0));
}

fn hash_u32_slice<H: StateHasher>(hash: &mut H, values: &[u32]) {
    hash_len(hash, values.len());
    for value in values {
        hash.u32(*value);
    }
}

pub(super) fn hash_len<H: StateHasher>(hash: &mut H, length: usize) {
    hash.u64(u64::try_from(length).expect("collection length must fit u64"));
}
