//! Canonical hash of frozen resolution mutations and entry choices.
use super::hash::hash_len;
use super::hash_entity::{hash_designations, hash_location, hash_role};
use super::{
    AttackingEntry, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, DiscardCause, EffectId,
    EntryIntegerInstruction, EvaluationRequest, LibraryEdge, LibraryPlacementOrder,
    RegionPlacement, ResolutionMutation, ZoneChangeRequest, ZoneDestination, ZoneMoveReason,
};
use vizier_core::{CanonicalEncode, CanonicalHasher};

impl CanonicalEncode for EntryIntegerInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.match_id);
        hash.bool(self.complete);
        hash_len(hash, self.mutations.len());
        for mutation in &self.mutations {
            hash.value(mutation);
        }
        hash_len(hash, self.answered.len());
        for object in &self.answered {
            hash.value(object);
        }
        hash_len(hash, self.values.len());
        for (object, values) in &self.values {
            hash.value(object);
            hash_len(hash, values.len());
            for value in values {
                hash.bool(value.is_some());
                if let Some(value) = value {
                    hash.value(value);
                }
            }
        }
        hash_len(hash, self.defenders.len());
        for (object, defender) in &self.defenders {
            hash.value(object);
            hash.value(defender);
        }
        hash.bool(self.recorded.is_some());
        if let Some(recorded) = &self.recorded {
            hash_len(hash, recorded.len());
            for object in recorded {
                hash.value(object);
            }
        }
        if self.copies_settled {
            hash.bool(true);
        }
    }
}
impl CanonicalEncode for ZoneChangeRequest {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.object);
        match &self.destination {
            ZoneDestination::Retire => hash.tag(0),
            ZoneDestination::Move {
                game,
                location,
                placement,
                role,
                counters,
                copy,
                face,
            } => {
                hash.tag(1);
                hash.u32(game.index());
                hash_location(hash, *location);
                match placement {
                    RegionPlacement::Top => hash.tag(0),
                    RegionPlacement::Bottom => hash.tag(1),
                    RegionPlacement::Position(index) => {
                        hash.tag(2);
                        hash.u32(*index);
                    }
                }
                hash_role(hash, role);
                hash_len(hash, counters.len());
                for (kind, value) in counters {
                    hash.u32(kind.0);
                    hash.i64(value.get());
                }
                hash.bool(copy.is_some());
                if let Some(copy) = copy {
                    hash.value(copy.as_ref());
                }
                optional_index(hash, face.map(vizier_content_magic::FaceDefId::index));
            }
        }
        match self.reason {
            ZoneMoveReason::Ordinary => hash.tag(0),
            ZoneMoveReason::Sacrifice => hash.tag(1),
            ZoneMoveReason::Mill => hash.tag(4),
            ZoneMoveReason::DeclinedMadness => hash.tag(5),
            ZoneMoveReason::RetainedDraw => hash.tag(6),
            ZoneMoveReason::Exploit(source) => {
                hash.tag(3);
                hash.value(&source);
            }
            ZoneMoveReason::Discard(cause) => {
                hash.tag(2);
                discard_cause(hash, cause);
            }
        }
        optional_index(hash, self.battlefield_actor.map(|actor| actor.0));
        hash.bool(self.library_placement.is_some());
        if let Some(placement) = self.library_placement {
            match placement.edge {
                LibraryEdge::Top => hash.tag(0),
                LibraryEdge::Bottom => hash.tag(1),
            }
            match placement.order {
                LibraryPlacementOrder::Public => hash.tag(0),
                LibraryPlacementOrder::ChosenBy(player) => {
                    hash.tag(1);
                    hash.u32(player.0);
                }
            }
        }
        optional_index(hash, self.face.map(vizier_content_magic::FaceDefId::index));
        for field in [self.face_down, self.cast_method] {
            hash.bool(field.is_some());
            if let Some(value) = field {
                optional_index(hash, value.map(|tag| tag.0));
            }
        }
        optional_index(
            hash,
            self.chosen_split_face
                .map(vizier_content_magic::FaceDefId::index),
        );
        hash_designations(hash, &self.entering_designations);
        if self.completed_cast {
            hash.bytes(b"vizier.zone-mutation.completed-cast.v1");
        }
        if self.resolved_epic {
            hash.bytes(b"vizier.zone-mutation.resolved-epic.v1");
        }
        if let Some(grant) = self.graveyard_cast_grant {
            hash.bytes(b"vizier.zone-mutation.graveyard-cast-grant.v1");
            hash.value(&grant.source);
            hash.u32(grant.ability.index());
        }
        if let Some(effect) = self.used_rule {
            hash.bytes(b"vizier.zone-mutation.used-rule.v1");
            hash.value(&effect);
        }
        if let Some(host) = &self.entry_host {
            hash.bytes(b"vizier.zone-mutation.entry-host.v1");
            hash.value(host);
        }
        if let Some(hosts) = &self.entry_host_among {
            hash.bytes(b"vizier.zone-mutation.entry-host-among.v1");
            hash_len(hash, hosts.len());
            for host in hosts {
                hash.value(host);
            }
        }
        if let Some(host) = self.exiled_with {
            hash.bytes(b"vizier.zone-mutation.exiled-with.v1");
            hash.value(&host);
        }
        match self.exile_body {
            Some(crate::state::ExileBody::Static(source, ability)) => {
                hash.bytes(b"vizier.zone-mutation.exile-body.v1");
                hash.value(&source);
                hash.u32(ability.index());
            }
            Some(crate::state::ExileBody::DelayedReturn(effect)) => {
                hash.bytes(b"vizier.zone-mutation.exile-return.v1");
                hash.value(&effect);
            }
            None => {}
        }
    }
}
impl CanonicalEncode for ResolutionMutation {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::ReturnTransformed { target, controller } => {
                hash.tag(13);
                hash.value(target);
                hash.u32(controller.0);
            }
            Self::EnterAttacking { target, entry } => {
                hash.tag(1);
                hash.value(target);
                hash.value(entry);
            }
            Self::RevealKnowledge(events) => {
                hash.tag(17);
                hash_len(hash, events.len());
                for event in events {
                    hash.value(event);
                }
            }
            Self::Events(events) => {
                hash.tag(2);
                hash_len(hash, events.len());
                for event in events {
                    hash.value(event);
                }
            }
            Self::Library(super::LibraryEdit::Shuffle(shuffle)) => {
                hash.tag(3);
                hash.u32(shuffle.player.0);
                hash_len(hash, shuffle.excluded.len());
                for object in &shuffle.excluded {
                    hash.value(object);
                }
            }
            Self::Library(super::LibraryEdit::Reorder(reorder)) => {
                hash.tag(if reorder.random { 16 } else { 15 });
                hash.u32(reorder.player.0);
                hash.bool(reorder.end == super::LibraryEnd::Bottom);
                hash_len(hash, reorder.objects.len());
                for object in &reorder.objects {
                    hash.value(object);
                }
            }
            Self::MiracleReveal(object) => {
                hash.tag(14);
                hash.value(object);
            }
            Self::Reveal(object) => {
                hash.tag(4);
                hash.value(object);
            }
            Self::Draw(draw) => {
                hash.tag(5);
                hash.value(&EvaluationRequest::Draw(*draw));
            }
            Self::RandomDiscard(request) => {
                hash.tag(6);
                hash.u32(request.player.0);
                hash.i64(request.count);
                discard_cause(hash, request.cause);
                hash_len(hash, request.library_top.len());
                for object in &request.library_top {
                    hash.value(object);
                }
                hash.bool(request.selection.is_some());
                if let Some(selected) = &request.selection {
                    hash.u32(selected.player.0);
                    hash.i64(selected.count);
                    discard_cause(hash, selected.cause);
                    hash.value(&selected.event);
                }
            }
            Self::ZoneChanges(requests) => {
                hash.tag(7);
                hash_len(hash, requests.len());
                for request in requests {
                    hash.value(request);
                }
            }
            Self::ConditionalZoneMove(plan) => {
                hash.tag(8);
                hash.value(plan);
            }
            Self::ReleaseLinkedExiles { source, actor } => {
                hash.tag(9);
                hash.value(source);
                hash.value(actor);
            }
            Self::ApplyMovedObjectEffects {
                target,
                continuous_effect,
                replacement_effect,
                ability,
                source,
                controller,
                program,
                counter_change,
                unearth,
                suspect,
                haste_effect,
                schedule_effect,
                keyword_until_next_turn,
            } => {
                hash.tag(10);
                hash.value(target);
                optional_effect(hash, *continuous_effect);
                optional_effect(hash, *replacement_effect);
                optional_index(hash, ability.map(vizier_content_magic::AbilityDefId::index));
                hash.value(source);
                hash.u32(controller.0);
                hash.u32(program.index());
                hash.bool(counter_change.is_some());
                if let Some((before, after)) = counter_change {
                    hash.i64(*before);
                    hash.i64(*after);
                }
                hash.bool(*suspect);
                optional_index(hash, unearth.map(vizier_content_magic::AbilityDefId::index));
                optional_effect(hash, *haste_effect);
                optional_effect(hash, *schedule_effect);
                if let Some((effect, keyword)) = keyword_until_next_turn {
                    hash.bytes(b"moved-keyword-next-turn");
                    hash.value(effect);
                    hash.u32(keyword.index());
                }
            }
            Self::CaptureTurnStart(player) => {
                hash.tag(11);
                hash.u32(player.0);
            }
            Self::CompleteOpeningRound => hash.tag(12),
        }
    }
}
impl CanonicalEncode for AttackingEntry {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.u32(self.controller.0);
        hash.value(&self.defender);
        hash.u32(self.defending_player.0);
    }
}
impl CanonicalEncode for ConditionalZoneMovePlan {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Meld {
                requests,
                result,
                controller,
                attacking,
                entry_designations,
            } => {
                hash.tag(3);
                hash_len(hash, requests.len());
                for request in requests {
                    hash.value(request);
                }
                hash_len(hash, entry_designations.len());
                for designation in entry_designations {
                    hash.value(designation);
                }
                hash.u32(result.index());
                hash.u32(controller.0);
                hash.bool(attacking.is_some());
                if let Some(entry) = attacking {
                    hash.value(entry);
                }
            }
            Self::Single { request, then } => {
                hash.tag(1);
                hash.value(request);
                hash_len(hash, then.len());
                for followup in then {
                    hash.value(followup);
                }
            }
            Self::BatchWithDraws { requests } => {
                hash.tag(2);
                hash_len(hash, requests.len());
                for (request, draw) in requests {
                    hash.value(request);
                    hash.value(&EvaluationRequest::Draw(*draw));
                }
            }
            Self::AuraReanimation { request, binding } => {
                hash.tag(7);
                hash.bool(request.is_some());
                if let Some(request) = request {
                    hash.value(request);
                }
                hash.value(&binding.effect);
                hash.value(&binding.aura);
                hash.u32(binding.controller.0);
                hash.u32(binding.program.index());
                hash.u32(binding.departure.index());
            }
            Self::AttachOnEntry { request, host } => {
                hash.tag(8);
                hash.value(request);
                hash.value(host);
            }
            Self::BatchWithControlLoss { requests, watcher } => {
                hash.tag(4);
                hash_len(hash, requests.len());
                for request in requests {
                    hash.value(request);
                }
                hash.value(&watcher.effect);
                hash.value(&watcher.source);
                hash.u32(watcher.controller.0);
                hash.u32(watcher.program.index());
                hash.u32(watcher.ability.index());
            }
            Self::ConsultLibrary {
                player,
                name,
                initial_exile,
            } => {
                hash.tag(5);
                hash.u32(player.0);
                hash.u32(name.index());
                hash.u64(*initial_exile);
            }
            Self::NoteLinkedExilePayment { note, exile } => {
                hash.tag(6);
                super::hash_entity::hash_effect(hash, note);
                hash.bool(exile.is_some());
                if let Some((request, effect)) = exile {
                    hash.value(request);
                    hash.value(effect);
                }
            }
        }
    }
}
impl CanonicalEncode for ConditionalZoneMoveFollowup {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::ReturnTransformed { controller } => {
                hash.tag(6);
                hash.u32(controller.0);
            }
            Self::EnterAttacking(entry) => {
                hash.tag(1);
                hash.value(entry);
            }
            Self::EnterAttackingChosen(entry) => {
                hash.tag(7);
                hash.value(entry);
            }
            Self::ZoneChanges(requests) => {
                hash.tag(2);
                hash_len(hash, requests.len());
                for request in requests {
                    hash.value(request);
                }
            }
            Self::Draw(draw) => {
                hash.tag(3);
                hash.value(&EvaluationRequest::Draw(*draw));
            }
            Self::ReleaseLinkedExiles { source, actor } => {
                hash.tag(4);
                hash.value(source);
                hash.value(actor);
            }
            Self::ApplyMovedObjectEffects {
                continuous_effect,
                replacement_effect,
                ability,
                source,
                controller,
                program,
                counter_change,
                unearth,
                suspect,
                haste_effect,
                schedule_effect,
                keyword_until_next_turn,
            } => {
                hash.tag(5);
                optional_effect(hash, *continuous_effect);
                optional_effect(hash, *replacement_effect);
                optional_index(hash, ability.map(vizier_content_magic::AbilityDefId::index));
                hash.value(source);
                hash.u32(controller.0);
                hash.u32(program.index());
                hash.bool(counter_change.is_some());
                if let Some((before, after)) = counter_change {
                    hash.i64(*before);
                    hash.i64(*after);
                }
                hash.bool(*suspect);
                optional_index(hash, unearth.map(vizier_content_magic::AbilityDefId::index));
                optional_effect(hash, *haste_effect);
                optional_effect(hash, *schedule_effect);
                if let Some((effect, keyword)) = keyword_until_next_turn {
                    hash.bytes(b"moved-keyword-next-turn");
                    hash.value(effect);
                    hash.u32(keyword.index());
                }
            }
        }
    }
}
fn discard_cause(hash: &mut CanonicalHasher, cause: DiscardCause) {
    match cause {
        DiscardCause::Effect => hash.tag(1),
        DiscardCause::Cost => hash.tag(2),
        DiscardCause::TurnBased => hash.tag(3),
        DiscardCause::Cycling => hash.tag(4),
    }
}
fn optional_effect(hash: &mut CanonicalHasher, value: Option<EffectId>) {
    hash.bool(value.is_some());
    if let Some(value) = value {
        hash.value(&value);
    }
}
fn optional_index(hash: &mut CanonicalHasher, value: Option<u32>) {
    hash.bool(value.is_some());
    if let Some(value) = value {
        hash.u32(value);
    }
}
