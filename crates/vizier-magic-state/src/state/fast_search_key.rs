//! Fast symmetry-invariant 256-bit search transposition key for settled
//! single-game positions without active continuous effects or relations.
//!
//! Uses four independently seeded [`FastHasher`] lanes over active game state,
//! order-independent multisets for unordered zones (`Battlefield`, `Hand`,
//! `Graveyard`, `Exile`, `Command`) and `rules_history`, and ordered scans for
//! `Stack` and `Library`. Returns `None` whenever any rare or complex feature
//! is present so callers fall back cleanly to [`MagicState::rules_key`].

use std::hash::Hasher;

use vizier_core::{Hash256, ObjectId};

use super::fast_hash::{FastHasher, FastMap};
use super::{
    AttackOrigin, BlockStatus, CardSubstrate, CastMethod, CombatStage, CombatState,
    ComponentArrangement, ComponentOwner, DefenderRef, DesignationState, Duration, EndReason,
    ExecutionState, GameInstanceState, GameInstanceStatus, HistoryFactKind, HistoryMove,
    HistoryRecipient, HistorySpan, MagicState, ManaExpiry, ManaKind, MatchStatus, ObjectReference,
    ObjectRole, ObjectState, OpeningHandStatus, PlayerOutcome, PlayerParticipation, PlayerState,
    PriorityState, RegionScope, Representation, StackAbilityKind, StackChoices, TargetRef,
    TurnMachineState, TurnPlayer, TypedValue, WinLossDraw, ZoneKind,
};

const LANE_SEEDS: [u64; 4] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
];

#[derive(Clone)]
struct FastKey4([FastHasher; 4]);

impl FastKey4 {
    fn new() -> Self {
        Self([
            FastHasher::new(LANE_SEEDS[0]),
            FastHasher::new(LANE_SEEDS[1]),
            FastHasher::new(LANE_SEEDS[2]),
            FastHasher::new(LANE_SEEDS[3]),
        ])
    }

    #[inline]
    fn tag(&mut self, value: u8) {
        for lane in &mut self.0 {
            lane.write_u8(value);
        }
    }

    #[inline]
    fn bool(&mut self, value: bool) {
        self.tag(u8::from(value));
    }

    #[inline]
    fn u32(&mut self, value: u32) {
        for lane in &mut self.0 {
            lane.write_u32(value);
        }
    }

    #[inline]
    fn u64(&mut self, value: u64) {
        for lane in &mut self.0 {
            lane.write_u64(value);
        }
    }

    #[inline]
    fn i64(&mut self, value: i64) {
        for lane in &mut self.0 {
            lane.write_i64(value);
        }
    }

    #[inline]
    fn hash256(&mut self, value: Hash256) {
        for &chunk in value.0.as_chunks::<8>().0 {
            self.u64(u64::from_le_bytes(chunk));
        }
    }

    #[inline]
    fn words(&mut self) -> [u64; 4] {
        [
            self.0[0].finish(),
            self.0[1].finish(),
            self.0[2].finish(),
            self.0[3].finish(),
        ]
    }

    #[inline]
    fn finish(&self) -> Hash256 {
        let mut out = [0_u8; 32];
        for (idx, lane) in self.0.iter().enumerate() {
            out[idx * 8..(idx + 1) * 8].copy_from_slice(&lane.finish().to_le_bytes());
        }
        Hash256(out)
    }
}

#[derive(Default)]
struct MultisetAcc {
    sum: [u64; 4],
    xor: [u64; 4],
    count: u64,
}

impl MultisetAcc {
    #[inline]
    fn add(&mut self, words: [u64; 4]) {
        for (idx, word) in words.into_iter().enumerate() {
            self.sum[idx] = self.sum[idx].wrapping_add(word);
            self.xor[idx] ^= word;
        }
        self.count += 1;
    }

    #[inline]
    fn fold_into(&self, out: &mut FastKey4) {
        out.u64(self.count);
        for idx in 0..4 {
            out.u64(self.sum[idx]);
            out.u64(self.xor[idx]);
        }
    }
}

impl MagicState {
    /// Fast symmetry-invariant 256-bit key for single-search transposition
    /// tables. Returns `None` if any rare feature is present, signalling the
    /// caller to fall back to [`Self::rules_key`].
    #[must_use]
    pub fn try_fast_search_key(
        &self,
        bound: &[(u64, ObjectId)],
        include_rng: bool,
    ) -> Option<Hash256> {
        if self.instances.len() != 1
            || !self.relations().is_empty()
            || !self.owner_bindings.is_empty()
            || !self.records().is_empty()
        {
            return None;
        }
        let game = self.active_instance();
        if game.parent.is_some()
            || !game.teams.is_empty()
            || !game.team_ring.is_empty()
            || !game.designations.is_empty()
            || !game.dungeons.is_empty()
            || !game.commander_history.command_casts.is_empty()
            || !game.decision_authority.is_empty()
            || game.knowledge.viewers.iter().any(|(&viewer, k)| {
                k.controlled_player_grants.iter().any(|g| {
                    g.player != viewer
                        || g.game != game.id
                        || g.source != super::RulesSource::Rule(super::RuleTag(103))
                        || g.duration != Duration::Permanent
                })
                    || !k.object_grants.is_empty()
                    || !k.component_grants.is_empty()
                    || !k.region_grants.is_empty()
            })
            || game.flows.len() != 1
            || !matches!(game.execution, ExecutionState::Ready)
        {
            return None;
        }
        let flow = self.active_flow_context().ok()?.flow();
        if flow.turn.schedule.is_some()
            || !flow.pending_triggers.is_empty()
            || flow.stack.resolving.is_some()
            || !flow.stack.illegal_slots.is_empty()
        {
            return None;
        }

        let mut sigs: FastMap<ObjectId, [u64; 4]> = FastMap::default();
        let mut deferred_non_stack: Vec<(u8, u32, ObjectId)> = Vec::new();
        // Pass 1: signature for all non-stack, non-library active objects
        // whose designations do not reference another live object (lands,
        // hands, graveyards, exile, un-designated permanents).
        for region in game.regions.values() {
            if !region.containers.is_empty() {
                return None;
            }
            if matches!(region.kind, ZoneKind::Library | ZoneKind::Stack) {
                continue;
            }
            let zone_tag = zone_kind_tag(region.kind);
            let region_owner = region_scope_key(region.scope)?;
            for &object_id in &region.loose_objects {
                let object = self.objects().get(object_id)?;
                if object
                    .designations
                    .iter()
                    .any(|d| matches!(d.value, TypedValue::Object(_)))
                {
                    deferred_non_stack.push((zone_tag, region_owner, object_id));
                    continue;
                }
                let words =
                    hash_non_stack_object(self, &flow.turn, zone_tag, region_owner, object, &sigs)?;
                sigs.insert(object_id, words);
            }
        }
        // Pass 1b: non-stack objects whose designations reference another
        // object (e.g. CASTING_MANA_DESIGNATION SOURCE_SLOT pointing to a
        // tapped land hashed in Pass 1 or a LastKnown snapshot).
        for (zone_tag, region_owner, object_id) in deferred_non_stack {
            let object = self.objects().get(object_id)?;
            let words =
                hash_non_stack_object(self, &flow.turn, zone_tag, region_owner, object, &sigs)?;
            sigs.insert(object_id, words);
        }
        // Second pass: stack objects may reference battlefield/other objects as
        // targets or sources, so compute them after non-stack signatures.
        for region in game.regions.values() {
            if region.kind != ZoneKind::Stack {
                continue;
            }
            for &object_id in &region.loose_objects {
                let object = self.objects().get(object_id)?;
                let words = hash_stack_object(self, &sigs, object)?;
                sigs.insert(object_id, words);
            }
        }

        let mut key = FastKey4::new();
        hash_match_status(&mut key, &self.status);
        hash_game_status(&mut key, &game.status);
        key.tag(game.day_night as u8);
        key.u64(game.player_ring.len() as u64);
        for player in &game.player_ring {
            key.u32(player.0);
        }
        key.u64(game.knowledge.viewers.len() as u64);
        for (&viewer, k) in &game.knowledge.viewers {
            key.u32(viewer.0);
            key.u64(k.controlled_player_grants.len() as u64);
        }
        hash_turn(&mut key, &flow.turn);
        hash_priority(&mut key, &flow.priority);
        hash_combat(&mut key, self, flow.combat.as_deref(), &sigs)?;
        hash_players(&mut key, self, game, &sigs)?;
        hash_regions(self, &mut key, game, &sigs)?;
        hash_simple_effects(&mut key, self, &sigs)?;
        hash_rules_history_fast(&mut key, self, &game.rules_history.facts, &sigs)?;
        if include_rng {
            key.hash256(self.rng.commitment());
            key.u64(self.rng.stream());
            let pos = self.rng.word_position().to_le_bytes();
            for &word in pos.as_chunks::<8>().0 {
                key.u64(u64::from_le_bytes(word));
            }
        }
        if !bound.is_empty() {
            key.u64(bound.len() as u64);
            for &(handle, object_id) in bound {
                key.u64(handle);
                // Fall back when a bound object is in the library or has departed.
                let words = sigs.get(&object_id)?;
                key.tag(1);
                for word in words {
                    key.u64(*word);
                }
            }
        }
        Some(key.finish())
    }
}

fn region_scope_key(scope: RegionScope) -> Option<u32> {
    match scope {
        RegionScope::Shared => Some(u32::MAX),
        RegionScope::Player(player) => Some(player.0),
        RegionScope::Team(_) | RegionScope::Flow(_) => None,
    }
}

const fn mana_kind_tag(kind: ManaKind) -> u8 {
    match kind {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    }
}

fn zone_kind_tag(kind: ZoneKind) -> u8 {
    match kind {
        ZoneKind::Library => 1,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Stack => 5,
        ZoneKind::Exile => 6,
        ZoneKind::Command => 7,
        ZoneKind::Ante => 8,
    }
}

fn hash_component_owner(
    state: &MagicState,
    component: super::CardComponentId,
) -> Option<(u32, u32)> {
    let comp = state.components.get(component)?;
    if !comp.designations.is_empty() {
        return None;
    }
    let owner = match comp.owner {
        ComponentOwner::Player(player) => player.0,
        ComponentOwner::Binding(_) => return None,
    };
    Some((comp.definition.index(), owner))
}

fn hash_non_stack_object(
    state: &MagicState,
    turn: &TurnMachineState,
    zone_tag: u8,
    region_owner: u32,
    object: &ObjectState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<[u64; 4]> {
    if object.keyword_counter_stamps.is_some() {
        return None;
    }
    let mut h = FastKey4::new();
    h.tag(zone_tag);
    h.u32(region_owner);
    hash_simple_representation(state, &mut h, &object.representation)?;
    match &object.role {
        ObjectRole::ZoneCard => h.tag(1),
        ObjectRole::Permanent(perm) => {
            if !perm.damage.deathtouch_sources.is_empty() {
                return None;
            }
            h.tag(2);
            h.u32(perm.base_controller.0);
            h.bool(perm.tapped);
            h.bool(perm.phased_out);
            h.i64(perm.damage.marked.get());
            let controlled_since_turn_start = turn
                .player_turn_starts
                .get(&perm.base_controller)
                .is_some_and(|start| perm.controlled_since <= *start);
            h.bool(controlled_since_turn_start);
            h.bool(perm.last_declared_attacker_turn == Some(turn.turn));
        }
        ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    }
    h.u64(object.counters.len() as u64);
    for (kind, count) in &object.counters {
        h.u32(kind.0);
        h.i64(count.get());
    }
    hash_simple_designations(&mut h, state, &object.designations, sigs)?;
    Some(h.words())
}

fn hash_stack_object(
    state: &MagicState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
    object: &ObjectState,
) -> Option<[u64; 4]> {
    if object.keyword_counter_stamps.is_some() || !object.counters.is_empty() {
        return None;
    }
    let mut h = FastKey4::new();
    h.tag(5);
    match &object.role {
        ObjectRole::Spell(spell) => {
            hash_simple_representation(state, &mut h, &object.representation)?;
            h.tag(10);
            h.u32(spell.controller.0);
            h.u32(spell.cast_from.region.index());
            match spell.cast_via {
                CastMethod::Normal => h.tag(1),
                CastMethod::Alternative(tag) => {
                    h.tag(2);
                    h.u32(tag.0);
                }
                CastMethod::Copy => h.tag(3),
            }
            h.u32(spell.program.index());
            hash_simple_stack_choices(&mut h, &spell.choices, sigs)?;
            hash_payment_spent(&mut h, &spell.payment)?;
        }
        ObjectRole::StackAbility(ability) => {
            if !ability.captured.is_empty()
                || ability.source_tap_epoch.is_some()
                || ability.source_control_epoch.is_some()
            {
                return None;
            }
            h.tag(11);
            h.bool(ability.is_copy);
            h.u32(ability.owner.0);
            h.u32(ability.controller.0);
            h.tag(match ability.kind {
                StackAbilityKind::Activated => 1,
                StackAbilityKind::Triggered { .. } => 2,
                StackAbilityKind::ReflexiveTriggered { .. } => 3,
            });
            h.u32(ability.definition.index());
            h.u32(ability.program.index());
            hash_obj_ref(&mut h, state, &ability.source, sigs)?;
            hash_simple_stack_choices(&mut h, &ability.choices, sigs)?;
            hash_payment_spent(&mut h, &ability.payment)?;
        }
        _ => return None,
    }
    hash_simple_designations(&mut h, state, &object.designations, sigs)?;
    Some(h.words())
}

fn hash_simple_representation(
    state: &MagicState,
    h: &mut FastKey4,
    repr: &Representation,
) -> Option<()> {
    let Representation::CardLike(card) = repr else {
        return None;
    };
    if card.copy.is_some() || card.face.face_down.is_some() {
        return None;
    }
    h.u32(card.face.face.index());
    h.tag(card.face.orientation as u8);
    match &card.substrate {
        CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { component },
            ..
        } => {
            let (comp_def, owner) = hash_component_owner(state, *component)?;
            h.tag(1);
            h.u32(definition.index());
            h.u32(comp_def);
            h.u32(owner);
        }
        CardSubstrate::Token {
            definition,
            owner,
            creation_colors,
            creation_x,
            ..
        } => {
            if creation_x.is_some() {
                return None;
            }
            h.tag(2);
            h.u32(definition.index());
            h.u32(owner.0);
            h.bool(creation_colors.is_some());
            if let Some(colors) = creation_colors {
                h.tag(colors.bits());
            }
        }
        _ => return None,
    }
    Some(())
}

fn hash_simple_stack_choices(
    h: &mut FastKey4,
    choices: &StackChoices,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    let baseline = StackChoices {
        target_groups: choices.target_groups.clone(),
        held_as_cast: choices.held_as_cast,
        cast_outside_sorcery_timing: choices.cast_outside_sorcery_timing,
        ..StackChoices::default()
    };
    if *choices != baseline {
        return None;
    }
    h.bool(choices.held_as_cast);
    h.tag(choices.cast_outside_sorcery_timing as u8);
    h.u64(choices.target_groups.len() as u64);
    for group in &choices.target_groups {
        h.u32(group.restriction.0);
        h.u64(group.targets.len() as u64);
        for target in &group.targets {
            match target {
                TargetRef::Player(player) => {
                    h.tag(1);
                    h.u32(player.0);
                }
                TargetRef::Object(object) => {
                    h.tag(2);
                    let words = sigs.get(object)?;
                    for word in words {
                        h.u64(*word);
                    }
                }
                TargetRef::Team(team) => {
                    h.tag(3);
                    h.u32(team.0);
                }
            }
        }
    }
    Some(())
}

fn hash_payment_spent(h: &mut FastKey4, payment: &super::PaymentRecord) -> Option<()> {
    h.u64(payment.payments.len() as u64);
    for item in &payment.payments {
        if !matches!(item.source, super::RulesSource::Rule(_))
            && !matches!(item.source, super::RulesSource::Object(_))
        {
            return None;
        }
        h.tag(mana_kind_tag(item.kind));
        h.i64(item.amount.get());
    }
    Some(())
}

fn hash_simple_designations(
    h: &mut FastKey4,
    state: &MagicState,
    designations: &[DesignationState],
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    h.u64(designations.len() as u64);
    let mut acc = MultisetAcc::default();
    for d in designations {
        let mut dh = FastKey4::new();
        dh.u32(d.kind.0);
        dh.u32(u32::from(d.slot));
        match &d.duration {
            Duration::Permanent => dh.tag(1),
            Duration::UntilEndOfTurn(t) => {
                dh.tag(2);
                dh.u64(t.turn.0);
            }
            Duration::UntilEndOfCombat(t) => {
                dh.tag(3);
                dh.u64(t.turn.0);
            }
            Duration::UntilNextTurn {
                player,
                created_during,
                ..
            } => {
                dh.tag(4);
                dh.u32(player.0);
                dh.u64(created_during.0);
            }
            Duration::UntilNextStep {
                player,
                step,
                created_during,
                ..
            } => {
                dh.tag(5);
                dh.u32(player.0);
                dh.tag(*step as u8);
                dh.u64(created_during.0);
            }
            _ => return None,
        }
        match &d.value {
            TypedValue::Bool(v) => {
                dh.tag(2);
                dh.bool(*v);
            }
            TypedValue::Integer(v) => {
                dh.tag(3);
                dh.i64(v.get());
            }
            TypedValue::Player(p) => {
                dh.tag(4);
                dh.u32(p.0);
            }
            TypedValue::Rule(tag) => {
                dh.tag(5);
                dh.u32(tag.0);
            }
            TypedValue::Color(color) => {
                dh.tag(6);
                dh.tag(*color as u8);
            }
            TypedValue::BasicLandType(land) => {
                dh.tag(7);
                dh.tag(*land as u8);
            }
            TypedValue::AbilityDefinition(id) => {
                dh.tag(8);
                dh.u32(id.index());
            }
            TypedValue::CardDefinition(id) => {
                dh.tag(9);
                dh.u32(id.index());
            }
            TypedValue::CardName(id) => {
                dh.tag(10);
                dh.u32(id.index());
            }
            TypedValue::CreatureType(id) => {
                dh.tag(11);
                dh.u32(id.index());
            }
            TypedValue::CardType(id) => {
                dh.tag(12);
                dh.u32(id.index());
            }
            TypedValue::KeywordAbility(id) => {
                dh.tag(13);
                dh.u32(id.index());
            }
            TypedValue::Object(reference) => {
                dh.tag(14);
                hash_obj_ref(&mut dh, state, reference, sigs)?;
            }
            TypedValue::Component(_) => return None,
        }
        acc.add(dh.words());
    }
    acc.fold_into(h);
    Some(())
}

fn hash_obj_ref(
    h: &mut FastKey4,
    state: &MagicState,
    reference: &ObjectReference,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    match reference {
        ObjectReference::Live(object) => {
            let words = sigs.get(object)?;
            h.tag(1);
            for word in words {
                h.u64(*word);
            }
            Some(())
        }
        ObjectReference::LastKnown(id) => {
            let snapshot = state.last_known.get(*id)?;
            if !snapshot.relations.is_empty() {
                return None;
            }
            h.tag(2);
            h.u32(snapshot.effective_owner.0);
            h.u32(snapshot.object.location.region.index());
            hash_simple_representation(state, h, &snapshot.object.representation)?;
            h.u32(snapshot.characteristics.name.index());
            h.u32(
                snapshot
                    .characteristics
                    .controller
                    .map_or(u32::MAX, |p| p.0),
            );
            h.i64(
                snapshot
                    .characteristics
                    .power
                    .map_or(i64::MIN, vizier_core::CheckedI64::get),
            );
            h.i64(
                snapshot
                    .characteristics
                    .toughness
                    .map_or(i64::MIN, vizier_core::CheckedI64::get),
            );
            Some(())
        }
    }
}

fn hash_match_status(h: &mut FastKey4, status: &MatchStatus) {
    match status {
        MatchStatus::InProgress => h.tag(1),
        MatchStatus::Ended {
            outcomes, reason, ..
        } => {
            h.tag(2);
            hash_outcomes(h, outcomes, *reason);
        }
    }
}

fn hash_game_status(h: &mut FastKey4, status: &GameInstanceStatus) {
    match status {
        GameInstanceStatus::Running => h.tag(1),
        GameInstanceStatus::Retired { .. } => h.tag(3),
        GameInstanceStatus::Complete {
            outcomes, reason, ..
        } => {
            h.tag(2);
            hash_outcomes(h, outcomes, *reason);
        }
    }
}

fn hash_end_reason(h: &mut FastKey4, reason: EndReason) {
    match reason {
        EndReason::LifeTotal => h.tag(1),
        EndReason::EmptyLibrary => h.tag(2),
        EndReason::Concession => h.tag(3),
        EndReason::Rule(tag) => {
            h.tag(4);
            h.u32(tag.0);
        }
    }
}

fn hash_outcomes(h: &mut FastKey4, outcomes: &[PlayerOutcome], reason: EndReason) {
    hash_end_reason(h, reason);
    h.u64(outcomes.len() as u64);
    for outcome in outcomes {
        h.u32(outcome.player.0);
        h.tag(match outcome.result {
            WinLossDraw::Win => 1,
            WinLossDraw::Loss => 2,
            WinLossDraw::Draw => 3,
        });
    }
}

fn hash_turn(h: &mut FastKey4, turn: &TurnMachineState) {
    h.u64(turn.turn.0);
    h.u64(turn.ordinal);
    match turn.player {
        TurnPlayer::Active(p) => {
            h.tag(1);
            h.u32(p.0);
        }
        TurnPlayer::Departed(p) => {
            h.tag(2);
            h.u32(p.0);
        }
    }
    h.u32(turn.normal_turn_player.0);
    h.tag(turn.phase as u8);
    h.tag(turn.step.map_or(0, |s| (s as u8) + 1));
    h.u64(turn.step_ordinal);
    h.u32(turn.cleanup_iteration);
    h.bool(turn.past_second_main);
}

fn hash_priority(h: &mut FastKey4, priority: &PriorityState) {
    match priority {
        PriorityState::Unavailable => h.tag(0),
        PriorityState::TriggerPlacement { holder } => {
            h.tag(2);
            h.u32(holder.0);
        }
        PriorityState::Window {
            holder,
            started_with,
            passed,
            ..
        } => {
            h.tag(1);
            h.u32(holder.0);
            h.u32(started_with.0);
            h.u64(passed.len() as u64);
            for p in passed {
                h.u32(p.0);
            }
        }
    }
}

fn hash_combat(
    h: &mut FastKey4,
    state: &MagicState,
    combat: Option<&CombatState>,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    let Some(combat) = combat else {
        h.tag(0);
        return Some(());
    };
    h.tag(1);
    if let Some(damage) = &combat.damage_step {
        h.tag(1);
        h.tag(damage.kind as u8);
        h.tag(damage.assignment_phase as u8);
        h.bool(damage.first_step_occurred);
        let mut ns_acc = MultisetAcc::default();
        for obj in &damage.first_step_non_strikers {
            ns_acc.add(*sigs.get(obj)?);
        }
        ns_acc.fold_into(h);
        let mut asgn_acc = MultisetAcc::default();
        for assignment in &damage.assignments {
            let mut ah = FastKey4::new();
            for w in sigs.get(&assignment.source)? {
                ah.u64(*w);
            }
            ah.u64(assignment.recipients.len() as u64);
            for div in &assignment.recipients {
                match &div.recipient {
                    super::CombatDamageRecipient::Object(r) => {
                        ah.tag(1);
                        hash_obj_ref(&mut ah, state, r, sigs)?;
                    }
                    super::CombatDamageRecipient::Defender(d) => {
                        ah.tag(2);
                        hash_defender(&mut ah, state, d, sigs)?;
                    }
                }
                ah.i64(div.amount.get());
            }
            asgn_acc.add(ah.words());
        }
        asgn_acc.fold_into(h);
    } else {
        h.tag(0);
    }
    h.u32(combat.phase_owner.0);
    h.bool(combat.had_attackers);
    h.tag(match combat.stage {
        CombatStage::Beginning => 1,
        CombatStage::AttackersDeclared => 2,
        CombatStage::BlockersDeclared => 3,
        CombatStage::Damage => 4,
        CombatStage::Complete => 5,
    });
    h.u64(combat.attacking_players.len() as u64);
    for p in &combat.attacking_players {
        h.u32(p.0);
    }
    h.u64(combat.defending_players.len() as u64);
    for p in &combat.defending_players {
        h.u32(p.0);
    }
    h.u64(combat.declared_defenders.len() as u64);
    for p in &combat.declared_defenders {
        h.u32(p.0);
    }
    h.u64(combat.player_attacks.len() as u64);
    for &(a, d) in &combat.player_attacks {
        h.u32(a.0);
        h.u32(d.0);
    }
    let mut att_acc = MultisetAcc::default();
    for att in &combat.attackers {
        if att.band.is_some() {
            return None;
        }
        let mut ah = FastKey4::new();
        let words = sigs.get(&att.attacker)?;
        for w in words {
            ah.u64(*w);
        }
        ah.u32(att.controller.0);
        ah.tag(match att.origin {
            AttackOrigin::Declared => 1,
            AttackOrigin::PutAttacking => 2,
            AttackOrigin::EffectMadeAttacking => 3,
            AttackOrigin::PutAttackingStated => 4,
            AttackOrigin::PutAttackingSide => 5,
            AttackOrigin::Reselecting => 6,
        });
        hash_defender(&mut ah, state, &att.declared_defender, sigs)?;
        ah.bool(att.current_defender.is_some());
        if let Some(cur) = &att.current_defender {
            hash_defender(&mut ah, state, cur, sigs)?;
        }
        ah.u32(att.defending_player.0);
        ah.tag(match att.block_status {
            BlockStatus::Unblocked => 0,
            BlockStatus::BecameBlocked { .. } => 1,
        });
        ah.u64(att.blockers_seen.len() as u64);
        att_acc.add(ah.words());
    }
    att_acc.fold_into(h);
    let mut blk_acc = MultisetAcc::default();
    for blk in &combat.blockers {
        let mut bh = FastKey4::new();
        let words = sigs.get(&blk.blocker)?;
        for w in words {
            bh.u64(*w);
        }
        bh.u32(blk.controller.0);
        bh.u64(blk.attackers.len() as u64);
        for att_id in &blk.attackers {
            let aw = sigs.get(att_id)?;
            for w in aw {
                bh.u64(*w);
            }
        }
        blk_acc.add(bh.words());
    }
    blk_acc.fold_into(h);
    Some(())
}

fn hash_defender(
    h: &mut FastKey4,
    state: &MagicState,
    defender: &DefenderRef,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    match defender {
        DefenderRef::Player(p) => {
            h.tag(1);
            h.u32(p.0);
        }
        DefenderRef::Planeswalker(r) => {
            h.tag(2);
            hash_obj_ref(h, state, r, sigs)?;
        }
        DefenderRef::Battle(r) => {
            h.tag(3);
            hash_obj_ref(h, state, r, sigs)?;
        }
    }
    Some(())
}

fn hash_players(
    h: &mut FastKey4,
    state: &MagicState,
    game: &GameInstanceState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    h.u64(game.players.len() as u64);
    for (pid, player) in &game.players {
        h.u32(pid.0);
        hash_player(h, state, player, sigs)?;
    }
    Some(())
}

fn hash_player(
    h: &mut FastKey4,
    state: &MagicState,
    player: &PlayerState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    if !player.outside_game.is_empty() {
        return None;
    }
    match player.participation {
        PlayerParticipation::Playing => h.tag(1),
        PlayerParticipation::Lost { reason, .. } => {
            h.tag(2);
            hash_end_reason(h, reason);
        }
        PlayerParticipation::Conceded { .. } => h.tag(3),
        PlayerParticipation::Left { .. } => h.tag(4),
    }
    h.i64(player.starting_life.get());
    h.i64(player.life.get());
    h.tag(player.speed.value);
    h.bool(player.unlimited_mana);
    h.u64(player.counters.len() as u64);
    for (kind, count) in &player.counters {
        h.u32(kind.0);
        h.i64(count.get());
    }
    hash_simple_designations(h, state, &player.designations, sigs)?;
    // Mana pool is ordered (payments index into it).
    h.u64(player.mana.len() as u64);
    for unit in &player.mana {
        if !unit.riders.is_empty() || unit.cast_only.is_some() {
            return None;
        }
        h.tag(mana_kind_tag(unit.kind));
        h.i64(unit.amount.get());
        h.bool(unit.snow);
        h.tag(match unit.expires {
            ManaExpiry::Step => 1,
            ManaExpiry::Phase => 2,
            ManaExpiry::Turn => 3,
            ManaExpiry::Never => 4,
        });
        h.u64(unit.restrictions.len() as u64);
        for r in &unit.restrictions {
            h.u32(r.0);
        }
        hash_obj_ref(h, state, &unit.source, sigs)?;
    }
    let u = &player.turn_usage;
    h.u64(u.turn.0);
    h.i64(u.lands_played.get());
    h.i64(u.cards_drawn.get());
    h.bool(u.drew_in_draw_step);
    h.bool(u.would_draw);
    h.i64(u.spells_cast.get());
    h.i64(u.previous_turn_spells_cast.get());
    h.i64(u.nonhand_spells_cast.get());
    for q in &u.qualified_spells_cast {
        h.i64(q.get());
    }
    h.i64(u.attacks_declared.get());
    h.u32(player.failed_draw_attempts);
    h.u32(player.opening_hand.starting_size);
    h.u32(player.opening_hand.free_mulligans);
    h.u32(player.opening_hand.mulligans_taken);
    h.tag(match player.opening_hand.status {
        OpeningHandStatus::ChoosingStartingPlayer => 1,
        OpeningHandStatus::Deciding => 2,
        OpeningHandStatus::Kept => 3,
        OpeningHandStatus::MulliganDeclared => 4,
        OpeningHandStatus::Bottoming => 5,
        OpeningHandStatus::PregameFinished => 6,
    });
    Some(())
}

fn hash_regions(
    state: &MagicState,
    h: &mut FastKey4,
    game: &GameInstanceState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    h.u64(game.regions.len() as u64);
    for region in game.regions.values() {
        h.tag(zone_kind_tag(region.kind));
        h.u32(region_scope_key(region.scope)?);
        match region.kind {
            ZoneKind::Library => {
                h.u64(region.loose_objects.len() as u64);
                for &object_id in &region.loose_objects {
                    let object = state.objects().get(object_id)?;
                    if !object.counters.is_empty()
                        || !object.designations.is_empty()
                        || object.keyword_counter_stamps.is_some()
                    {
                        return None;
                    }
                    let Representation::CardLike(card) = &object.representation else {
                        return None;
                    };
                    if card.copy.is_some() || card.face.face_down.is_some() {
                        return None;
                    }
                    let CardSubstrate::Components {
                        definition,
                        arrangement: ComponentArrangement::Single { component },
                        ..
                    } = &card.substrate
                    else {
                        return None;
                    };
                    let (_, owner) = hash_component_owner(state, *component)?;
                    h.u32(definition.index());
                    h.u32(owner);
                }
            }
            ZoneKind::Stack => {
                h.u64(region.loose_objects.len() as u64);
                for &object_id in &region.loose_objects {
                    let words = sigs.get(&object_id)?;
                    for word in words {
                        h.u64(*word);
                    }
                }
            }
            ZoneKind::Battlefield
            | ZoneKind::Hand
            | ZoneKind::Graveyard
            | ZoneKind::Exile
            | ZoneKind::Command
            | ZoneKind::Ante => {
                let mut acc = MultisetAcc::default();
                for &object_id in &region.loose_objects {
                    let words = sigs.get(&object_id)?;
                    acc.add(*words);
                }
                acc.fold_into(h);
            }
        }
    }
    Some(())
}

fn hash_simple_effects(
    h: &mut FastKey4,
    state: &MagicState,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    let mut acc = MultisetAcc::default();
    for (_, effect) in state.effects().iter() {
        let super::EffectKind::Continuous(cont) = &effect.kind else {
            return None;
        };
        if !cont.duration_conditions.is_empty() || cont.parts.is_empty() {
            return None;
        }
        let super::AffectedSetPolicy::Locked(targets) = &cont.affected else {
            return None;
        };
        let mut eh = FastKey4::new();
        eh.u32(effect.game.index());
        eh.u32(effect.program.index());
        match &effect.duration {
            Duration::Permanent => eh.tag(1),
            Duration::UntilEndOfTurn(t) => {
                eh.tag(2);
                eh.u64(t.turn.0);
            }
            _ => return None,
        }
        eh.u64(targets.len() as u64);
        for target in targets {
            hash_obj_ref(&mut eh, state, target, sigs)?;
        }
        eh.u64(cont.parts.len() as u64);
        for part in &cont.parts {
            if part.layer
                != super::ContinuousLayer::PowerToughness(super::PowerToughnessLayer::Modify)
            {
                return None;
            }
            eh.u32(part.operation.0);
            eh.u32(u32::from(part.capture_range.start));
            eh.u32(u32::from(part.capture_range.end));
        }
        eh.u64(effect.captured.len() as u64);
        for value in &effect.captured {
            match value {
                TypedValue::Object(reference) => {
                    eh.tag(1);
                    hash_obj_ref(&mut eh, state, reference, sigs)?;
                }
                TypedValue::Integer(n) => {
                    eh.tag(2);
                    eh.i64(n.get());
                }
                TypedValue::Player(p) => {
                    eh.tag(3);
                    eh.u32(p.0);
                }
                TypedValue::Bool(b) => {
                    eh.tag(4);
                    eh.bool(*b);
                }
                _ => return None,
            }
        }
        acc.add(eh.words());
    }
    acc.fold_into(h);
    Some(())
}

fn hash_rules_history_fast(
    h: &mut FastKey4,
    state: &MagicState,
    facts: &super::HistoryFacts,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    let mut acc = MultisetAcc::default();
    for fact in facts {
        let mut fh = FastKey4::new();
        fh.u64(fact.turn.0);
        fh.tag(match fact.span {
            HistorySpan::Turn => 1,
            HistorySpan::Game => 2,
        });
        match &fact.kind {
            HistoryFactKind::TurnEnded { player } => {
                fh.tag(6);
                fh.u32(player.0);
            }
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => {
                fh.tag(15);
                fh.u32(player.0);
                fh.tag(tally.tag());
                fh.i64(amount.get());
            }
            HistoryFactKind::Happened { object, happening } => {
                fh.tag(20);
                hash_obj_ref(&mut fh, state, object, sigs)?;
                fh.u64(u64::from(happening.code()));
            }
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => {
                fh.tag(4);
                fh.u32(player.0);
                if let Some(card) = card {
                    fh.tag(1);
                    hash_obj_ref(&mut fh, state, card, sigs)?;
                } else {
                    fh.tag(0);
                }
                fh.u32(*ordinal);
            }
            HistoryFactKind::Moved { object, change } => {
                fh.tag(16);
                if let Some(obj) = object {
                    fh.tag(1);
                    hash_obj_ref(&mut fh, state, obj, sigs)?;
                } else {
                    fh.tag(0);
                }
                hash_move_fast(&mut fh, change);
            }
            HistoryFactKind::LifeGained { player, amount } => {
                fh.tag(11);
                fh.u32(player.0);
                fh.i64(amount.get());
            }
            HistoryFactKind::PermanentLeft { controller } => {
                fh.tag(7);
                fh.u32(controller.0);
            }
            HistoryFactKind::NonlandPermanentLeft => fh.tag(9),
            HistoryFactKind::NonlandPermanentEntered { controller } => {
                fh.tag(12);
                fh.u32(controller.0);
            }
            HistoryFactKind::SpellWarped => fh.tag(10),
            HistoryFactKind::FriendlyTargeted { object } => {
                fh.tag(13);
                hash_obj_ref(&mut fh, state, object, sigs)?;
            }
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => {
                fh.tag(14);
                hash_obj_ref(&mut fh, state, permanent, sigs)?;
                fh.u32(controller.0);
            }
            HistoryFactKind::Discarded { player, card } => {
                fh.tag(8);
                fh.u32(player.0);
                hash_obj_ref(&mut fh, state, card, sigs)?;
            }
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => {
                fh.tag(1);
                if let Some(src) = source {
                    fh.tag(1);
                    hash_obj_ref(&mut fh, state, src, sigs)?;
                } else {
                    fh.tag(0);
                }
                fh.u32(u32::from(*source_types));
                fh.u32(u32::from(*recipient_types));
                hash_recipient_fast(&mut fh, state, recipient, sigs)?;
                fh.i64(amount.get());
            }
            HistoryFactKind::DamagedThisGame { source, recipient } => {
                fh.tag(2);
                hash_obj_ref(&mut fh, state, source, sigs)?;
                hash_recipient_fast(&mut fh, state, recipient, sigs)?;
            }
            HistoryFactKind::Died { creature, arrivals } => {
                fh.tag(3);
                hash_obj_ref(&mut fh, state, creature, sigs)?;
                fh.u64(arrivals.len() as u64);
                for arrival in arrivals {
                    hash_obj_ref(&mut fh, state, arrival, sigs)?;
                }
            }
            HistoryFactKind::TappedForAbility { permanent, source } => {
                fh.tag(5);
                if let Some(perm) = permanent {
                    fh.tag(1);
                    hash_obj_ref(&mut fh, state, perm, sigs)?;
                } else {
                    fh.tag(0);
                }
                hash_obj_ref(&mut fh, state, source, sigs)?;
            }
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => {
                fh.tag(21);
                fh.tag(act.tag());
                hash_obj_ref(&mut fh, state, actor, sigs)?;
                hash_obj_ref(&mut fh, state, object, sigs)?;
                hash_move_fast(&mut fh, actor_face);
                hash_move_fast(&mut fh, object_face);
            }
        }
        acc.add(fh.words());
    }
    acc.fold_into(h);
    Some(())
}

fn hash_recipient_fast(
    h: &mut FastKey4,
    state: &MagicState,
    recipient: &HistoryRecipient,
    sigs: &FastMap<ObjectId, [u64; 4]>,
) -> Option<()> {
    match recipient {
        HistoryRecipient::Player(p) => {
            h.tag(1);
            h.u32(p.0);
            Some(())
        }
        HistoryRecipient::Object(o) => {
            h.tag(2);
            hash_obj_ref(h, state, o, sigs)
        }
    }
}

fn hash_move_fast(h: &mut FastKey4, value: &HistoryMove) {
    h.tag(value.from.map_or(0, vizier_rules::HistoryZone::tag));
    h.tag(value.to.map_or(0, vizier_rules::HistoryZone::tag));
    h.tag(
        u8::from(value.departed)
            | u8::from(value.attacked) << 1
            | u8::from(value.kindred) << 2
            | u8::from(value.sacrificed) << 3
            | u8::from(value.kicked) << 4
            | u8::from(value.face_down) << 5
            | u8::from(!value.keywords.is_empty()) << 6
            | u8::from(value.damage.is_some()) << 7,
    );
    if let Some(damage) = value.damage {
        h.tag(
            u8::from(damage.combat) | u8::from(damage.permanent) << 1 | u8::from(damage.spell) << 2,
        );
        h.i64(damage.amount);
        h.tag(u8::from(damage.player.is_some()));
        if let Some(player) = damage.player {
            h.u32(player.0);
        }
        h.u32(damage.source);
    }
    for kw in &value.keywords {
        h.u32(kw.index());
    }
    h.u32(u32::from(value.card_types));
    h.u32(u32::from(value.supertypes));
    for sub in &value.subtypes {
        h.u32(sub.index());
    }
    h.u32(u32::from(value.colors));
    h.i64(value.mana_value);
    h.i64(value.power);
    h.i64(value.toughness);
    h.bool(value.token);
    h.u32(value.controller.map_or(u32::MAX, |p| p.0));
    h.u32(value.owner.0);
}
