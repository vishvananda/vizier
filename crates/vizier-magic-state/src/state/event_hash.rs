use std::collections::VecDeque;

use vizier_core::{CanonicalEncode, CanonicalHasher};

use super::hash_key::StateHasher;

use super::hash::{
    hash_combat, hash_designation_values, hash_execution, hash_flow_status, hash_len,
    hash_mana_cast_restriction, hash_match_status, hash_participation, hash_priority,
    hash_scheduler, hash_team_participation, hash_turn,
};
use super::hash_entity::{
    hash_copy_state, hash_damage, hash_duration, hash_effect, hash_entity_id, hash_face_state,
    hash_last_known, hash_location, hash_mana_expiry, hash_mana_kind, hash_object, hash_object_id,
    hash_object_reference, hash_option_event, hash_option_object, hash_permanent, hash_record,
    hash_relation, hash_rules_source, hash_stack_choices, hash_typed_values, hash_visibility_scope,
};
use super::{
    CauseRef, CommittedEvent, ComponentOwner, DamageEvent, DamageRecipient, EventProvenance,
    MagicEventKind, ManaUnit, PendingTrigger, PlayerTurnUsage, RandomOutcomeEvent, RegionPlacement,
    RegionRandomSelectionEvent, RegionReorderEvent, RegionShuffleEvent, ZoneChangeBatch,
    ZoneTransition,
};

pub fn hash_committed_event(hash: &mut CanonicalHasher, value: &CommittedEvent) {
    hash.u64(value.sequence.0);
    hash_event_provenance(hash, &value.provenance);
    hash_visibility_scope(hash, &value.visibility);
    hash_event_kind(hash, &value.kind);
}

fn hash_event_provenance(hash: &mut CanonicalHasher, value: &EventProvenance) {
    hash_rules_source(hash, &value.source);
    match value.cause {
        CauseRef::Command(command) => {
            hash.tag(1);
            hash.u64(command.0);
        }
        CauseRef::Event(event) => {
            hash.tag(2);
            hash.u64(event.0);
        }
        CauseRef::Action(action) => {
            hash.tag(3);
            hash.u64(action.0);
        }
        CauseRef::Rule(rule) => {
            hash.tag(4);
            hash.u32(rule.0);
        }
    }
    hash_option_event(hash, value.parent);
    hash.u64(value.transaction.0);
}

#[path = "event_hash_card_flow.rs"]
mod card_flow;
#[path = "event_hash_collect_evidence.rs"]
mod collect_evidence;
#[path = "event_hash_room.rs"]
mod room;

fn hash_event_kind(hash: &mut CanonicalHasher, value: &MagicEventKind) {
    match value {
        MagicEventKind::RoomFullyUnlocked { .. } => room::hash(hash, value),
        MagicEventKind::RoomDoorsUnlocked {
            game,
            room,
            player,
            before,
            after,
        } => {
            hash.tag(54);
            hash.u32(game.index());
            hash_object_id(hash, *room);
            hash.u32(player.0);
            hash_designation_values(hash, before);
            hash_designation_values(hash, after);
        }
        MagicEventKind::EvidenceCollected { .. } => collect_evidence::hash(hash, value),
        MagicEventKind::Surveilled {
            game,
            player,
            requested,
            looked,
        } => {
            hash.tag(52);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.u64(*requested);
            hash.u64(*looked);
        }
        MagicEventKind::KeywordActionPerformed {
            game,
            player,
            action,
            amount,
            object,
            other,
        } => {
            hash.tag(57);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.tag(action.tag());
            if *amount > 0 {
                hash.u64(*amount);
            }
            if let Some(object) = object {
                hash_object_id(hash, *object);
            }
            if let Some(other) = other {
                hash.tag(1);
                hash_object_id(hash, *other);
            }
        }
        MagicEventKind::CardsLookedAt {
            game,
            player,
            count,
        } => {
            hash.tag(53);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.u64(*count);
        }
        MagicEventKind::ObjectsMerged {
            target,
            over,
            spell,
        } => card_flow::hash_mutation(hash, *target, *over, spell),
        MagicEventKind::RegionShuffled(value) => hash_region_shuffle(hash, value),
        MagicEventKind::RegionReordered(value) => hash_region_reorder(hash, value),
        MagicEventKind::RegionRandomSelection(value) => hash_region_random_selection(hash, value),
        MagicEventKind::RandomOutcome(value) => hash_random_outcome(hash, value),
        MagicEventKind::ObjectCoinFlip(value) => {
            hash.tag(55);
            hash_random_outcome_payload(hash, &value.random);
            hash.u32(value.player.0);
            hash_object_id(hash, value.object);
            hash.u32(u32::from(value.ordinal));
        }
        MagicEventKind::CalledCoinFlip(value) => {
            hash.tag(56);
            hash_random_outcome_payload(hash, &value.random);
            hash.u32(value.player.0);
            hash.bool(value.call_heads);
            hash.u64(value.ordinal);
        }
        MagicEventKind::DamageDealt(value) => {
            hash.tag(27);
            hash_damage_event(hash, value);
        }
        MagicEventKind::CardsDrawn {
            game,
            player,
            cards,
        } => card_flow::hash_cards_drawn(hash, *game, *player, cards),
        MagicEventKind::ZoneChanged(value) => {
            hash.tag(1);
            hash_zone_change(hash, value);
        }
        MagicEventKind::ObjectCreated { object, placement } => {
            hash.tag(2);
            hash_object(hash, object);
            hash_placement(hash, *placement);
        }
        MagicEventKind::ManaChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(4);
            hash.u32(game.index());
            hash.u32(player.0);
            hash_mana_units(hash, before);
            hash_mana_units(hash, after);
        }
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(5);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.i64(before.get());
            hash.i64(after.get());
        }
        MagicEventKind::TurnUsageChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(6);
            hash.u32(game.index());
            hash.u32(player.0);
            hash_turn_usage(hash, before);
            hash_turn_usage(hash, after);
        }
        MagicEventKind::FailedDrawAttemptsChanged {
            game,
            player,
            before,
            after,
        } => hash_failed_draw_attempts(hash, game.index(), player.0, *before, *after),
        MagicEventKind::PlayerDesignationsChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(7);
            hash.u32(game.index());
            hash.u32(player.0);
            hash_designation_values(hash, before);
            hash_designation_values(hash, after);
        }
        MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } => {
            hash.tag(34);
            hash_object_id(hash, *object);
            hash_designation_values(hash, before);
            hash_designation_values(hash, after);
        }
        MagicEventKind::ParticipationChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(8);
            hash.u32(game.index());
            hash.u32(player.0);
            hash_participation(hash, before);
            hash_participation(hash, after);
        }
        MagicEventKind::TeamParticipationChanged {
            game,
            team,
            before,
            after,
        } => {
            hash.tag(29);
            hash.u32(game.index());
            hash.u32(team.0);
            hash_team_participation(hash, before);
            hash_team_participation(hash, after);
        }
        value @ (MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }) => hash_object_mutation(hash, value),
        MagicEventKind::CardSpecialized(change) => {
            hash.tag(230);
            hash_object_id(hash, change.object);
            hash.u32(change.component.index());
            for definition in change.definitions {
                hash.u32(definition.index());
            }
            for face in change.faces {
                hash.u32(face.index());
            }
        }
        MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            by,
        } => {
            hash.tag(11);
            hash_object_id(hash, *object);
            hash.u32(kind.0);
            hash.i64(before.get());
            hash.i64(after.get());
            if let Some(player) = by {
                hash.tag(1);
                hash.u32(player.0);
            }
        }
        MagicEventKind::ComponentOwnerChanged {
            component,
            before,
            after,
        } => {
            hash.tag(32);
            hash.u32(component.index());
            hash_component_owner(hash, *before);
            hash_component_owner(hash, *after);
        }
        MagicEventKind::ObjectKnowledgeGranted { .. } => hash_knowledge_event(hash, value),
        MagicEventKind::PlayerCounterChanged {
            game,
            player,
            kind,
            before,
            after,
        } => {
            hash.tag(12);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.u32(kind.0);
            hash.i64(before.get());
            hash.i64(after.get());
        }
        MagicEventKind::TeamCounterChanged {
            game,
            team,
            kind,
            before,
            after,
        } => {
            hash.tag(13);
            hash.u32(game.index());
            hash.u32(team.0);
            hash.u32(kind.0);
            hash.i64(before.get());
            hash.i64(after.get());
        }
        MagicEventKind::EffectCreated(value) => {
            hash.tag(14);
            hash_effect(hash, value);
        }
        MagicEventKind::EffectRemoved { effect, before } => {
            hash.tag(15);
            hash_entity_id(hash, effect.slot, effect.generation);
            hash_effect(hash, before);
        }
        MagicEventKind::RegenerationShieldUsed { effect, before } => {
            hash.tag(54);
            hash_entity_id(hash, effect.slot, effect.generation);
            hash_effect(hash, before);
        }
        MagicEventKind::EffectChanged {
            effect,
            before,
            after,
        } => hash_effect_change(hash, *effect, before, after),
        MagicEventKind::RelationCreated(value) => {
            hash.tag(16);
            hash_relation(hash, value);
        }
        MagicEventKind::RelationRemoved { relation, before } => {
            hash.tag(17);
            hash_entity_id(hash, relation.slot, relation.generation);
            hash_relation(hash, before);
        }
        value => hash_control_mutation(hash, value),
    }
}

fn hash_object_mutation(hash: &mut CanonicalHasher, value: &MagicEventKind) {
    match value {
        MagicEventKind::ObjectInformationCaptured(value) => {
            hash.tag(43);
            hash_last_known(hash, value);
        }
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by,
        } => {
            hash.tag(9);
            hash_object_id(hash, *object);
            hash_permanent(hash, before);
            hash_permanent(hash, after);
            if let Some(player) = tapped_by {
                hash.tag(1);
                hash.u32(player.0);
            }
        }
        MagicEventKind::CopyStateChanged {
            object,
            before,
            after,
        } => {
            hash.tag(35);
            hash_object_id(hash, *object);
            hash_optional_copy_state(hash, before.as_deref());
            hash_optional_copy_state(hash, after.as_deref());
        }
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        } => {
            hash.tag(38);
            hash_object_id(hash, *object);
            hash_face_state(hash, before);
            hash_face_state(hash, after);
        }
        MagicEventKind::StackChoicesChanged {
            object,
            before,
            after,
        } => {
            hash.tag(36);
            hash_object_id(hash, *object);
            hash_stack_choices(hash, before);
            hash_stack_choices(hash, after);
        }
        MagicEventKind::SpellControllerChanged {
            object,
            before,
            after,
        } => {
            hash.tag(240);
            hash_object_id(hash, *object);
            hash.u32(before.0);
            hash.u32(after.0);
        }
        MagicEventKind::DamageChanged {
            object,
            before,
            after,
        } => {
            hash.tag(10);
            hash_object_id(hash, *object);
            hash_damage(hash, before);
            hash_damage(hash, after);
        }
        _ => unreachable!("object mutation has another event kind"),
    }
}

fn hash_optional_copy_state(hash: &mut CanonicalHasher, value: Option<&super::CopyState>) {
    if let Some(value) = value {
        hash.tag(1);
        hash_copy_state(hash, value);
    } else {
        hash.tag(0);
    }
}

fn hash_knowledge_event(hash: &mut CanonicalHasher, value: &MagicEventKind) {
    let MagicEventKind::ObjectKnowledgeGranted {
        game,
        viewer,
        grants,
        observation,
    } = value
    else {
        unreachable!("knowledge event")
    };
    hash.tag(34);
    hash.u32(game.index());
    hash.u32(viewer.0);
    hash_len(hash, grants.len());
    for grant in grants {
        hash.u64(grant.id.0);
        hash.u32(grant.game.index());
        hash_object_id(hash, grant.object);
        hash.u32(u32::from(grant.facts.0));
        hash_rules_source(hash, &grant.source);
        hash.u64(grant.created_at.0);
        hash_duration(hash, &grant.duration);
    }
    if let Some(observation) = observation {
        hash.tag(match observation {
            crate::state::CardObservation::Looked => 1,
            crate::state::CardObservation::Revealed => 2,
        });
    }
}

fn hash_effect_change(
    hash: &mut CanonicalHasher,
    effect: super::EffectId,
    before: &super::EffectState,
    after: &super::EffectState,
) {
    hash.tag(33);
    hash_entity_id(hash, effect.slot, effect.generation);
    hash_effect(hash, before);
    hash_effect(hash, after);
}

fn hash_region_shuffle(hash: &mut CanonicalHasher, value: &RegionShuffleEvent) {
    hash.tag(30);
    hash.u32(value.game.index());
    hash.u32(value.region.index());
    hash_object_list(hash, &value.before);
    hash_object_list(hash, &value.after);
    hash_object_list(hash, &value.excluded);
    hash.u64(value.before_identity_epoch);
    hash.u64(value.after_identity_epoch);
    value.rng_before.encode_canonical(hash);
    value.rng_after.encode_canonical(hash);
    hash.u64(value.draws.len().try_into().expect("shuffle draw count"));
    for draw in &value.draws {
        draw.encode_canonical(hash);
    }
}

fn hash_region_random_selection(hash: &mut CanonicalHasher, value: &RegionRandomSelectionEvent) {
    hash.tag(34);
    hash.u32(value.game.index());
    hash.u32(value.region.index());
    hash_object_list(hash, &value.candidates);
    hash_object_list(hash, &value.selected);
    value.rng_before.encode_canonical(hash);
    value.rng_after.encode_canonical(hash);
    hash.u64(value.draws.len().try_into().expect("selection draw count"));
    for draw in &value.draws {
        draw.encode_canonical(hash);
    }
}

impl CanonicalEncode for RegionRandomSelectionEvent {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_region_random_selection(hash, self);
    }
}

fn hash_random_outcome(hash: &mut CanonicalHasher, value: &RandomOutcomeEvent) {
    hash.tag(39);
    hash_random_outcome_payload(hash, value);
}

fn hash_random_outcome_payload(hash: &mut CanonicalHasher, value: &RandomOutcomeEvent) {
    hash.u32(value.game.index());
    value.rng_before.encode_canonical(hash);
    value.rng_after.encode_canonical(hash);
    value.draw.encode_canonical(hash);
}

fn hash_region_reorder(hash: &mut CanonicalHasher, value: &RegionReorderEvent) {
    hash.tag(37);
    hash.u32(value.game.index());
    hash.u32(value.region.index());
    hash_object_list(hash, &value.before);
    hash_object_list(hash, &value.after);
    hash_object_list(hash, &value.affected);
    hash.u64(value.before_identity_epoch);
    hash.u64(value.after_identity_epoch);
}

fn hash_failed_draw_attempts(
    hash: &mut CanonicalHasher,
    game: u32,
    player: u32,
    before: u32,
    after: u32,
) {
    hash.tag(31);
    hash.u32(game);
    hash.u32(player);
    hash.u32(before);
    hash.u32(after);
}

fn hash_control_mutation(hash: &mut CanonicalHasher, value: &MagicEventKind) {
    match value {
        MagicEventKind::InherentAbilityRemoved { object } => {
            hash.tag(46);
            hash_object(hash, object);
        }
        MagicEventKind::SpeedChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(45);
            hash.u32(game.index());
            hash.u32(player.0);
            super::speed::hash_speed(hash, *before);
            super::speed::hash_speed(hash, *after);
        }

        MagicEventKind::OpeningHandChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(42);
            hash.u32(game.index());
            hash.u32(player.0);
            super::hash::hash_opening_hand(hash, *before);
            super::hash::hash_opening_hand(hash, *after);
        }
        MagicEventKind::DungeonProgressChanged {
            game,
            player,
            before,
            after,
        } => {
            hash.tag(49);
            hash.u32(game.index());
            hash.u32(player.0);
            super::dungeon_progress::hash(hash, before);
            super::dungeon_progress::hash(hash, after);
        }
        MagicEventKind::DayNightChanged {
            game,
            before,
            after,
        } => {
            hash.tag(47);
            hash.u32(game.index());
            hash.tag(*before as u8);
            hash.tag(*after as u8);
        }
        MagicEventKind::GameInstanceCreated(instance) => {
            hash.tag(40);
            super::hash::hash_instance(hash, instance);
        }
        MagicEventKind::GameInstanceStatusChanged {
            game,
            before,
            after,
        } => {
            hash.tag(41);
            hash.u32(game.index());
            super::hash::hash_game_status(hash, before);
            super::hash::hash_game_status(hash, after);
        }
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before,
            after,
        } => {
            hash_control_header(hash, 18, game.index(), flow.slot, flow.generation);
            hash_priority(hash, before);
            hash_priority(hash, after);
        }
        MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        } => {
            hash_control_header(hash, 19, game.index(), flow.slot, flow.generation);
            hash_turn(hash, before);
            hash_turn(hash, after);
        }
        MagicEventKind::CombatChanged {
            game,
            flow,
            before,
            after,
        } => {
            hash_control_header(hash, 20, game.index(), flow.slot, flow.generation);
            hash_combat(hash, before.as_deref());
            hash_combat(hash, after.as_deref());
        }
        MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before,
            after,
        } => {
            hash_control_header(hash, 21, game.index(), flow.slot, flow.generation);
            hash_pending_triggers(hash, before);
            hash_pending_triggers(hash, after);
        }
        MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before,
            after,
            observed_start,
            observed_draw_floor,
            illegal_slots,
        } => {
            hash_control_header(hash, 22, game.index(), flow.slot, flow.generation);
            hash_option_object(hash, *before);
            hash_option_object(hash, *after);
            hash.bool(observed_start.is_some());
            if let Some(start) = observed_start {
                hash.u64(start.0);
            }
            hash.bool(observed_draw_floor.is_some());
            if let Some(floor) = observed_draw_floor {
                hash.u32(*floor);
            }
            if !illegal_slots.is_empty() {
                hash.u64(illegal_slots.len() as u64);
                for slot in illegal_slots {
                    hash.u32(*slot);
                }
            }
        }
        MagicEventKind::FlowStatusChanged {
            game,
            flow,
            before,
            after,
        } => {
            hash_control_header(hash, 23, game.index(), flow.slot, flow.generation);
            hash_flow_status(hash, before);
            hash_flow_status(hash, after);
        }
        MagicEventKind::ExecutionChanged {
            game,
            before,
            after,
        } => {
            hash.tag(24);
            hash.u32(game.index());
            hash_execution(hash, before);
            hash_execution(hash, after);
        }
        MagicEventKind::SchedulerChanged { before, after } => {
            hash.tag(25);
            hash_scheduler(hash, before);
            hash_scheduler(hash, after);
        }
        MagicEventKind::MatchStatusChanged { before, after } => {
            hash.tag(26);
            hash_match_status(hash, before);
            hash_match_status(hash, after);
        }
        MagicEventKind::RulesHistoryChanged {
            game,
            before,
            after,
        } => {
            hash.tag(44);
            hash.u32(game.index());
            crate::state::hash::hash_rules_history(hash, before);
            crate::state::hash::hash_rules_history(hash, after);
        }
        MagicEventKind::RulesHistoryAppended { game, added } => {
            hash.tag(58);
            hash.u32(game.index());
            crate::state::hash::hash_history_facts(hash, added);
        }
        MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::ObjectInformationCaptured(_) => unreachable!("classified state mutation"),
    }
}

fn hash_component_owner(hash: &mut CanonicalHasher, owner: ComponentOwner) {
    match owner {
        ComponentOwner::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        ComponentOwner::Binding(binding) => {
            hash.tag(2);
            hash.u32(binding.index());
        }
    }
}

fn hash_object_list(hash: &mut CanonicalHasher, values: &[vizier_core::ObjectId]) {
    hash.u64(values.len().try_into().expect("object count"));
    for value in values {
        hash_object_id(hash, *value);
    }
}

pub(super) fn hash_damage_event<H: StateHasher>(hash: &mut H, value: &DamageEvent) {
    hash.u64(
        value
            .assignments
            .len()
            .try_into()
            .expect("assignment count"),
    );
    for assignment in &value.assignments {
        hash_object_reference(hash, &assignment.source);
        hash.bool(assignment.combat);
        hash.bool(assignment.deathtouch);
        // Only damage with an exception adds to the hash.
        if !assignment.exceptions.is_empty() {
            for list in assignment.exceptions.lists() {
                hash.u64(list.len().try_into().expect("recipient count"));
                for object in list {
                    hash_object_id(hash, *object);
                }
            }
        }
        hash.bool(assignment.infect.is_some());
        if let Some(infect) = &assignment.infect {
            hash.bool(infect.creatures_only);
            hash.u64(infect.creatures.len().try_into().expect("creature count"));
            for object in &infect.creatures {
                hash_object_id(hash, *object);
            }
            // Only damage that spares a recipient adds to the hash. No
            // count of recipients takes the marker's value.
            if !infect.spared_creatures.is_empty() || !infect.spared_players.is_empty() {
                hash.u64(u64::MAX);
                hash.u64(
                    infect
                        .spared_creatures
                        .len()
                        .try_into()
                        .expect("creature count"),
                );
                for object in &infect.spared_creatures {
                    hash_object_id(hash, *object);
                }
                hash.u64(
                    infect
                        .spared_players
                        .len()
                        .try_into()
                        .expect("player count"),
                );
                for player in &infect.spared_players {
                    hash.u64(u64::from(player.0));
                }
            }
            if !infect.counted_creatures.is_empty() {
                hash.u64(u64::MAX - 1);
                hash.u64(
                    infect
                        .counted_creatures
                        .len()
                        .try_into()
                        .expect("creature count"),
                );
                for (object, counters) in &infect.counted_creatures {
                    hash_object_id(hash, *object);
                    hash.i64(counters.get());
                }
            }
        }
        hash.u64(
            assignment
                .recipients
                .len()
                .try_into()
                .expect("recipient count"),
        );
        for recipient in &assignment.recipients {
            match recipient {
                DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } => {
                    hash.tag(1);
                    hash.u32(game.index());
                    hash.u32(player.0);
                    hash.i64(amount.get());
                }
                DamageRecipient::Object { object, amount } => {
                    hash.tag(2);
                    hash_object_id(hash, *object);
                    hash.i64(amount.get());
                }
            }
        }
    }
    hash_damage_prevention(hash, &value.prevention);
    hash_damage_life_loss(hash, &value.results);
}

pub fn hash_damage_life_loss<H: StateHasher>(
    hash: &mut H,
    results: &[crate::state::DamageLifeLoss],
) {
    hash.u64(results.len().try_into().expect("damage life loss count"));
    for result in results {
        hash.u32(result.game.index());
        hash.u32(result.player.0);
        hash.i64(result.amount.get());
    }
}

pub fn hash_damage_prevention<H: StateHasher>(
    hash: &mut H,
    prevention: &[crate::state::DamagePrevention],
) {
    use crate::state::DamagePrevention;
    let has_receipts = prevention
        .iter()
        .any(|row| matches!(row, DamagePrevention::Receipt(_)));
    // Shield-only events retain their digest. The sentinel is outside the
    // bounded prevention vector and separates receipt-bearing encodings.
    if has_receipts {
        hash.u64(u64::MAX);
    }
    hash.u64(
        prevention
            .len()
            .try_into()
            .expect("prevention result count"),
    );
    for row in prevention {
        match row {
            DamagePrevention::Shield(result) => {
                if has_receipts {
                    hash.tag(1);
                }
                hash.effect(result.effect);
                hash.i64(result.prevented.get());
                hash.i64(result.shield_before.get());
                hash.i64(result.shield_after.get());
            }
            DamagePrevention::Receipt(receipt) => {
                hash.tag(2);
                hash_object_reference(hash, &receipt.source);
                match receipt.recipient {
                    DamageRecipient::Player {
                        game,
                        player,
                        amount,
                    } => {
                        hash.tag(1);
                        hash.u32(game.index());
                        hash.u32(player.0);
                        hash.i64(amount.get());
                    }
                    DamageRecipient::Object { object, amount } => {
                        hash.tag(2);
                        hash_object_id(hash, object);
                        hash.i64(amount.get());
                    }
                }
                hash.bool(receipt.by.is_some());
                if let Some(by) = &receipt.by {
                    hash_object_reference(hash, by);
                }
            }
        }
    }
}

fn hash_control_header(
    hash: &mut CanonicalHasher,
    tag: u8,
    game: u32,
    flow_slot: u32,
    flow_generation: u32,
) {
    hash.tag(tag);
    hash.u32(game);
    hash_entity_id(hash, flow_slot, flow_generation);
}

pub(super) fn hash_zone_change<H: StateHasher>(hash: &mut H, value: &ZoneChangeBatch) {
    hash.u32(value.game.index());
    hash.bool(value.simultaneous);
    hash.u64(
        value
            .transitions
            .len()
            .try_into()
            .expect("transition count"),
    );
    for transition in &value.transitions {
        hash_zone_transition(hash, transition);
    }
    hash.u64(value.relations.len().try_into().expect("relation count"));
    for relation in &value.relations {
        hash.relation(relation.old_relation);
        hash_relation(hash, &relation.before);
        match &relation.new_relation {
            Some(after) => {
                hash.tag(1);
                hash_relation(hash, after);
            }
            None => hash.tag(0),
        }
    }
    hash.u64(value.records.len().try_into().expect("record count"));
    for record in &value.records {
        hash.u32(record.record.index());
        hash_record(hash, &record.before);
        hash_record(hash, &record.after);
    }
    match &value.entry_attachment {
        Some(attachment) => {
            hash.tag(1);
            hash_relation(hash, attachment);
        }
        None => hash.tag(0),
    }
}

fn hash_zone_transition<H: StateHasher>(hash: &mut H, value: &ZoneTransition) {
    hash_object_id(hash, value.old_object);
    hash.u64(value.successors.len().try_into().expect("successor count"));
    for successor in &value.successors {
        hash.u64(
            successor
                .component_lineage
                .len()
                .try_into()
                .expect("component lineage count"),
        );
        for component in &successor.component_lineage {
            hash.component(*component);
        }
        hash_object(hash, &successor.object);
        hash_zone_position(hash, successor.to);
    }
    hash_zone_position(hash, value.from);
    hash_last_known(hash, &value.last_known);
    match value.reason {
        super::ZoneMoveReason::Ordinary => hash.tag(1),
        super::ZoneMoveReason::Sacrifice => hash.tag(3),
        super::ZoneMoveReason::Mill => hash.tag(5),
        super::ZoneMoveReason::DeclinedMadness => hash.tag(6),
        super::ZoneMoveReason::RetainedDraw => hash.tag(7),
        super::ZoneMoveReason::Exploit(source) => {
            hash.tag(4);
            hash_object_id(hash, source);
        }
        super::ZoneMoveReason::Discard(cause) => {
            hash.tag(2);
            hash.tag(match cause {
                super::DiscardCause::Effect => 1,
                super::DiscardCause::Cost => 2,
                super::DiscardCause::TurnBased => 3,
                super::DiscardCause::Cycling => 4,
            });
        }
    }
    match value.battlefield_actor {
        None => hash.tag(0),
        Some(actor) => {
            hash.tag(1);
            hash.u32(actor.0);
        }
    }
    match value.library_placement {
        None => hash.tag(0),
        Some(evidence) => {
            hash.tag(1);
            hash.tag(match evidence.edge {
                super::LibraryEdge::Top => 1,
                super::LibraryEdge::Bottom => 2,
            });
            match evidence.order {
                super::LibraryPlacementOrder::Public => hash.tag(1),
                super::LibraryPlacementOrder::ChosenBy(player) => {
                    hash.tag(2);
                    hash.u32(player.0);
                }
            }
        }
    }
}

fn hash_zone_position<H: StateHasher>(hash: &mut H, value: super::ZonePosition) {
    hash_location(hash, value.location);
    hash.u32(value.index);
}

fn hash_placement(hash: &mut CanonicalHasher, value: RegionPlacement) {
    match value {
        RegionPlacement::Top => hash.tag(1),
        RegionPlacement::Bottom => hash.tag(2),
        RegionPlacement::Position(position) => {
            hash.tag(3);
            hash.u32(position);
        }
    }
}

fn hash_mana_units(hash: &mut CanonicalHasher, values: &[ManaUnit]) {
    hash.u64(values.len().try_into().expect("mana unit count"));
    for value in values {
        hash_mana_kind(hash, value.kind);
        hash.i64(value.amount.get());
        hash_object_reference(hash, &value.source);
        hash.u64(value.produced_by.0);
        hash.u64(
            value
                .restrictions
                .len()
                .try_into()
                .expect("restriction count"),
        );
        for restriction in &value.restrictions {
            hash.u32(restriction.0);
        }
        hash.u64(value.riders.len().try_into().expect("rider count"));
        for rider in &value.riders {
            hash.u32(rider.0);
        }
        hash.bool(value.snow);
        hash_mana_expiry(hash, value.expires);
        hash_mana_cast_restriction(hash, value.cast_only.as_ref());
    }
}

fn hash_turn_usage(hash: &mut CanonicalHasher, value: &PlayerTurnUsage) {
    hash.u64(value.turn.0);
    hash.i64(value.lands_played.get());
    hash.i64(value.cards_drawn.get());
    hash.i64(value.spells_cast.get());
    hash.i64(value.previous_turn_spells_cast.get());
    if value.nonhand_spells_cast.get() != 0 {
        hash.bytes(b"vizier.player.nonhand-spells.v1");
        hash.i64(value.nonhand_spells_cast.get());
    }
    super::turn_usage::hash_qualified_casts(hash, &value.qualified_spells_cast);
    super::turn_usage::hash_draw_step(hash, value.drew_in_draw_step);
    super::turn_usage::hash_would_draw(hash, value.would_draw);
    hash.i64(value.attacks_declared.get());
}

fn hash_pending_triggers(hash: &mut CanonicalHasher, values: &VecDeque<PendingTrigger>) {
    hash.u64(values.len().try_into().expect("pending trigger count"));
    for value in values {
        hash.u64(value.id.0);
        super::speed::hash_origin(hash, &value.origin);
        hash.u32(value.controller.0);
        hash.u64(value.caused_by.0);
        hash.tag(value.placement.tag());
        hash_typed_values(hash, &value.captured);
    }
}

#[cfg(feature = "test-support")]
pub fn hash_event_for_test(value: &CommittedEvent) -> vizier_core::Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-complete-event-envelope-v3");
    hash_committed_event(&mut hash, value);
    hash.finish()
}

impl vizier_core::CanonicalEncode for MagicEventKind {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash_event_kind(hash, self);
    }
}
