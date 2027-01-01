#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

use super::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, DiscardCause, MagicEventKind, MatchId,
    RandomOutcomeEvent, RecordTransition, RegionPlacement, RegionRandomSelectionEvent,
    RegionReorderEvent, RegionShuffleEvent, RelationTransition, RngDraw, VecDeque, WireError,
    ZoneChangeBatch, ZoneMoveReason, ZonePosition, ZoneSuccessor, ZoneTransition, bounded,
    decode_choices, decode_combat, decode_component_id, decode_component_owner, decode_copy_state,
    decode_counter_kind_id, decode_damage, decode_effect, decode_entity, decode_execution,
    decode_face, decode_flow_status, decode_game_id, decode_lki, decode_location, decode_mana,
    decode_match_status, decode_object, decode_object_grant, decode_object_id,
    decode_participation, decode_pending_trigger, decode_permanent, decode_player, decode_priority,
    decode_record, decode_record_id, decode_reference, decode_region_id, decode_relation,
    decode_rng_algorithm, decode_scheduler, decode_team_id, decode_team_participation, decode_turn,
    decode_turn_usage, encode_component_id, encode_entity, encode_game_id, encode_lki,
    encode_location, encode_object, encode_object_id, encode_player, encode_record,
    encode_record_id, encode_relation, required, wire,
};
use crate::WireErrorKind;

pub(crate) fn decode_event_kind(
    value: wire::MagicEventKind,
    match_id: MatchId,
) -> Result<MagicEventKind, WireError> {
    use wire::magic_event_kind::Kind;
    match required(value.kind, "mutation.kind")? {
        Kind::DungeonProgressChanged(value) => crate::wire::dungeon::decode_event(value),
        Kind::InherentAbilityRemoved(value) => Ok(MagicEventKind::InherentAbilityRemoved {
            object: Box::new(decode_object(value)?),
        }),
        Kind::SpeedChanged(value) => super::speed::decode_speed_changed(value),
        Kind::ObjectInformationCaptured(value) => decode_lki(value)
            .map(|snapshot| MagicEventKind::ObjectInformationCaptured(Box::new(snapshot))),
        Kind::RegionShuffled(value) => decode_region_shuffle(value, match_id)
            .map(|event| MagicEventKind::RegionShuffled(Box::new(event))),
        Kind::RegionReordered(value) => {
            decode_region_reorder(value).map(MagicEventKind::RegionReordered)
        }
        Kind::RegionRandomSelection(value) => decode_region_random_selection(value, match_id)
            .map(|event| MagicEventKind::RegionRandomSelection(Box::new(event))),
        Kind::RandomOutcome(value) => decode_random_outcome(value, match_id)
            .map(|event| MagicEventKind::RandomOutcome(Box::new(event))),
        Kind::ObjectCoinFlip(value) => {
            let random = decode_random_outcome(
                required(value.random, "object_coin_flip.random")?,
                match_id,
            )?;
            if random.draw.domain != 2 || random.draw.result > 1 {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "coin_flip.draw",
                ));
            }
            let player = decode_player(required(value.player, "coin_flip.player")?);
            if let Some(called) = value.called {
                if value.object.is_some() || value.ordinal != 0 || called.ordinal == 0 {
                    return Err(WireError::new(
                        WireErrorKind::InvalidDomain,
                        "coin_flip.called",
                    ));
                }
                return Ok(MagicEventKind::CalledCoinFlip(Box::new(
                    vizier_magic::state::CalledCoinFlipEvent {
                        random,
                        player,
                        call_heads: called.call_heads,
                        ordinal: called.ordinal,
                    },
                )));
            }
            let ordinal = u16::try_from(value.ordinal)
                .ok()
                .filter(|&ordinal| ordinal < vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                .ok_or_else(|| {
                    WireError::new(WireErrorKind::InvalidDomain, "object_coin_flip.ordinal")
                })?;
            Ok(MagicEventKind::ObjectCoinFlip(Box::new(
                vizier_magic::state::ObjectCoinFlipEvent {
                    random,
                    player,
                    object: decode_object_id(required(value.object, "object_coin_flip.object")?)?,
                    ordinal,
                },
            )))
        }
        Kind::DamageDealt(value) => decode_damage_event(value).map(MagicEventKind::DamageDealt),
        Kind::RoomDoorsUnlocked(value) => Ok(MagicEventKind::RoomDoorsUnlocked {
            game: decode_game_id(value.game, "room_doors_unlocked.game")?,
            room: decode_object_id(required(value.room, "room_doors_unlocked.room")?)?,
            player: decode_player(required(value.player, "room_doors_unlocked.player")?),
            before: required(value.before, "room_doors_unlocked.before")?
                .values
                .into_iter()
                .map(super::super::decode_designation)
                .collect::<Result<_, _>>()?,
            after: required(value.after, "room_doors_unlocked.after")?
                .values
                .into_iter()
                .map(super::super::decode_designation)
                .collect::<Result<_, _>>()?,
        }),
        Kind::RoomFullyUnlocked(value) => Ok(MagicEventKind::RoomFullyUnlocked {
            game: super::decode_game_id(value.game, "room_fully_unlocked.game")?,
            room: super::decode_object_id(required(value.room, "room_fully_unlocked.room")?)?,
            player: super::decode_player(required(value.player, "room_fully_unlocked.player")?),
        }),
        Kind::EvidenceCollected(value) => super::collect_evidence::decode(value),
        Kind::CardsLookedAt(value) => {
            if value.count == 0 {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "cards_looked_at.count",
                ));
            }
            Ok(MagicEventKind::CardsLookedAt {
                game: decode_game_id(value.game, "cards_looked_at.game")?,
                player: decode_player(required(value.player, "cards_looked_at.player")?),
                count: value.count,
            })
        }
        Kind::KeywordActionPerformed(value) => Ok(MagicEventKind::KeywordActionPerformed {
            game: decode_game_id(value.game, "keyword_action_performed.game")?,
            player: decode_player(required(value.player, "keyword_action_performed.player")?),
            action: vizier_magic::state::PerformedKeywordAction::from_tag(value.action)
                .ok_or_else(|| {
                    WireError::new(WireErrorKind::UnknownTag, "keyword_action_performed.action")
                })?,
            amount: value.amount,
            object: value.object.map(decode_object_id).transpose()?,
            other: value.other.map(decode_object_id).transpose()?,
        }),
        Kind::Surveilled(value) => {
            if value.looked > value.requested {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "surveilled.looked",
                ));
            }
            Ok(MagicEventKind::Surveilled {
                game: decode_game_id(value.game, "surveilled.game")?,
                player: decode_player(required(value.player, "surveilled.player")?),
                requested: value.requested,
                looked: value.looked,
            })
        }
        Kind::CardsDrawn(value) => Ok(MagicEventKind::CardsDrawn {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "cards_drawn.player")?),
            cards: decode_zone_batch(required(value.cards, "cards_drawn.cards")?)?,
        }),
        Kind::ObjectsMerged(value) => decode_objects_merged(value),
        Kind::ZoneChanged(value) => decode_zone_batch(value).map(MagicEventKind::ZoneChanged),
        Kind::ObjectCreated(value) => Ok(MagicEventKind::ObjectCreated {
            object: Box::new(decode_object(required(
                value.object,
                "object_created.object",
            )?)?),
            placement: decode_placement(required(value.placement, "object_created.placement")?)?,
        }),
        Kind::ManaChanged(value) => Ok(MagicEventKind::ManaChanged {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "mana_changed.player")?),
            before: value
                .before
                .into_iter()
                .map(decode_mana)
                .collect::<Result<_, _>>()?,
            after: value
                .after
                .into_iter()
                .map(decode_mana)
                .collect::<Result<_, _>>()?,
        }),
        Kind::LifeChanged(value) => Ok(MagicEventKind::LifeChanged {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "life_changed.player")?),
            before: value.before.into(),
            after: value.after.into(),
        }),
        Kind::TurnUsageChanged(value) => Ok(MagicEventKind::TurnUsageChanged {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "turn_usage_changed.player")?),
            before: decode_turn_usage(required(value.before, "turn_usage_changed.before")?)?,
            after: decode_turn_usage(required(value.after, "turn_usage_changed.after")?)?,
        }),
        Kind::RulesHistoryChanged(value) => Ok(MagicEventKind::RulesHistoryChanged {
            game: decode_game_id(value.game, "rules_history_changed.game")?,
            before: crate::wire::decode_rules_history(required(
                value.before,
                "rules_history_changed.before",
            )?)?,
            after: crate::wire::decode_rules_history(required(
                value.after,
                "rules_history_changed.after",
            )?)?,
        }),
        Kind::RulesHistoryAppended(value) => {
            bounded(value.added.len(), "rules_history_appended.added")?;
            Ok(MagicEventKind::RulesHistoryAppended {
                game: decode_game_id(value.game, "rules_history_appended.game")?,
                added: value
                    .added
                    .into_iter()
                    .map(crate::wire::decode_history_fact)
                    .collect::<Result<Vec<_>, _>>()?,
            })
        }
        Kind::FailedDrawAttemptsChanged(value) => Ok(MagicEventKind::FailedDrawAttemptsChanged {
            game: decode_game_id(value.game, "failed_draw_attempts_changed.game")?,
            player: decode_player(required(
                value.player,
                "failed_draw_attempts_changed.player",
            )?),
            before: value.before,
            after: value.after,
        }),
        Kind::ParticipationChanged(value) => Ok(MagicEventKind::ParticipationChanged {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "participation_changed.player")?),
            before: decode_participation(required(value.before, "participation_changed.before")?)?,
            after: decode_participation(required(value.after, "participation_changed.after")?)?,
        }),
        Kind::TeamParticipationChanged(value) => Ok(MagicEventKind::TeamParticipationChanged {
            game: decode_game_id(value.game, "team_participation_changed.game")?,
            team: decode_team_id(value.team, "team_participation_changed.team")?,
            before: decode_team_participation(required(
                value.before,
                "team_participation_changed.before",
            )?)?,
            after: decode_team_participation(required(
                value.after,
                "team_participation_changed.after",
            )?)?,
        }),
        Kind::PlayerDesignationsChanged(value) => decode_player_designations(value),
        Kind::ObjectDesignationsChanged(value) => decode_object_designations(value),
        Kind::PermanentChanged(value) => Ok(MagicEventKind::PermanentChanged {
            object: decode_object_id(required(value.object, "permanent_changed.object")?)?,
            before: decode_permanent(required(value.before, "permanent_changed.before")?)?,
            after: decode_permanent(required(value.after, "permanent_changed.after")?)?,
            tapped_by: value.tapped_by.map(decode_player),
        }),
        Kind::CopyStateChanged(value) => Ok(MagicEventKind::CopyStateChanged {
            object: decode_object_id(required(value.object, "copy_state_changed.object")?)?,
            before: value
                .before
                .map(decode_copy_state)
                .transpose()?
                .map(Box::new),
            after: value
                .after
                .map(decode_copy_state)
                .transpose()?
                .map(Box::new),
        }),
        Kind::FaceStateChanged(value) => Ok(MagicEventKind::FaceStateChanged {
            object: decode_object_id(required(value.object, "face_state_changed.object")?)?,
            before: decode_face(required(value.before, "face_state_changed.before")?)?,
            after: decode_face(required(value.after, "face_state_changed.after")?)?,
        }),
        Kind::StackChoicesChanged(value) => Ok(MagicEventKind::StackChoicesChanged {
            object: decode_object_id(required(value.object, "stack_choices_changed.object")?)?,
            before: Box::new(decode_choices(required(
                value.before,
                "stack_choices_changed.before",
            )?)?),
            after: Box::new(decode_choices(required(
                value.after,
                "stack_choices_changed.after",
            )?)?),
        }),
        Kind::SpellControllerChanged(value) => Ok(MagicEventKind::SpellControllerChanged {
            object: decode_object_id(required(value.object, "spell_controller_changed.object")?)?,
            before: decode_player(required(value.before, "spell_controller_changed.before")?),
            after: decode_player(required(value.after, "spell_controller_changed.after")?),
        }),
        Kind::DamageChanged(value) => Ok(MagicEventKind::DamageChanged {
            object: decode_object_id(required(value.object, "damage_changed.object")?)?,
            before: decode_damage(required(value.before, "damage_changed.before")?)?,
            after: decode_damage(required(value.after, "damage_changed.after")?)?,
        }),
        Kind::ObjectCounterChanged(value) => Ok(MagicEventKind::ObjectCounterChanged {
            object: decode_object_id(required(value.object, "object_counter_changed.object")?)?,
            kind: decode_counter_kind_id(value.kind, "object_counter_changed.kind")?,
            before: value.before.into(),
            after: value.after.into(),
            by: value.by.map(decode_player),
        }),
        Kind::ComponentOwnerChanged(value) => Ok(MagicEventKind::ComponentOwnerChanged {
            component: decode_component_id(value.component, "component_owner_changed.component")?,
            before: decode_component_owner(required(
                value.before,
                "component_owner_changed.before",
            )?)?,
            after: decode_component_owner(required(value.after, "component_owner_changed.after")?)?,
        }),
        Kind::CardSpecialized(value) => Ok(MagicEventKind::CardSpecialized(
            crate::state::CardSpecialization {
                object: decode_object_id(required(value.object, "card_specialized.object")?)?,
                component: decode_component_id(value.component, "card_specialized.component")?,
                definitions: [value.definition_before, value.definition_after]
                    .map(vizier_content_magic::CardDefId::from_index),
                faces: [value.face_before, value.face_after]
                    .map(vizier_content_magic::FaceDefId::from_index),
            },
        )),
        Kind::ObjectKnowledgeGranted(value) => Ok(MagicEventKind::ObjectKnowledgeGranted {
            game: decode_game_id(value.game, "object_knowledge_granted.game")?,
            viewer: decode_player(required(value.viewer, "object_knowledge_granted.viewer")?),
            observation: match wire::CardObservation::try_from(value.observation) {
                Ok(wire::CardObservation::Unspecified) => None,
                Ok(wire::CardObservation::Looked) => Some(crate::state::CardObservation::Looked),
                Ok(wire::CardObservation::Revealed) => {
                    Some(crate::state::CardObservation::Revealed)
                }
                Err(_) => {
                    return Err(WireError::new(
                        WireErrorKind::InvalidDomain,
                        "object_knowledge_granted.observation",
                    ));
                }
            },
            grants: value
                .grants
                .into_iter()
                .map(decode_object_grant)
                .collect::<Result<_, _>>()?,
        }),
        Kind::PlayerCounterChanged(value) => Ok(MagicEventKind::PlayerCounterChanged {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "player_counter_changed.player")?),
            kind: decode_counter_kind_id(value.kind, "player_counter_changed.kind")?,
            before: value.before.into(),
            after: value.after.into(),
        }),
        Kind::TeamCounterChanged(value) => Ok(MagicEventKind::TeamCounterChanged {
            game: decode_game_id(value.game, "game")?,
            team: decode_team_id(value.team, "team_counter_changed.team")?,
            kind: decode_counter_kind_id(value.kind, "team_counter_changed.kind")?,
            before: value.before.into(),
            after: value.after.into(),
        }),
        Kind::EffectCreated(value) => {
            decode_effect(value).map(|effect| MagicEventKind::EffectCreated(Box::new(effect)))
        }
        value @ (Kind::FlowChanged(_)
        | Kind::EffectRemoved(_)
        | Kind::RegenerationShieldUsed(_)
        | Kind::EffectChanged(_)
        | Kind::RelationCreated(_)
        | Kind::RelationRemoved(_)
        | Kind::ExecutionChanged(_)
        | Kind::SchedulerChanged(_)
        | Kind::MatchStatusChanged(_)
        | Kind::GameInstanceCreated(_)
        | Kind::OpeningHandChanged(_)
        | Kind::DayNightChanged(_)
        | Kind::GameInstanceStatusChanged(_)) => decode_control_mutation(value, match_id),
    }
}

fn decode_control_mutation(
    value: wire::magic_event_kind::Kind,
    match_id: MatchId,
) -> Result<MagicEventKind, WireError> {
    use wire::magic_event_kind::Kind;
    match value {
        Kind::OpeningHandChanged(value) => Ok(MagicEventKind::OpeningHandChanged {
            game: decode_game_id(value.game, "opening_hand.game")?,
            player: decode_player(required(value.player, "opening_hand.player")?),
            before: super::super::topology::decode_opening_hand(required(
                value.before,
                "opening_hand.before",
            )?)?,
            after: super::super::topology::decode_opening_hand(required(
                value.after,
                "opening_hand.after",
            )?)?,
        }),
        Kind::DayNightChanged(value) => Ok(MagicEventKind::DayNightChanged {
            game: decode_game_id(value.game, "day_night.game")?,
            before: super::super::day_night::decode(value.before)?,
            after: super::super::day_night::decode(value.after)?,
        }),
        Kind::GameInstanceCreated(value) => Ok(MagicEventKind::GameInstanceCreated(Box::new(
            super::super::state::decode_instance(value, match_id)?,
        ))),
        Kind::GameInstanceStatusChanged(value) => Ok(MagicEventKind::GameInstanceStatusChanged {
            game: decode_game_id(value.game, "game")?,
            before: super::super::state::decode_instance_status(required(
                value.before,
                "instance_status.before",
            )?)?,
            after: super::super::state::decode_instance_status(required(
                value.after,
                "instance_status.after",
            )?)?,
        }),
        Kind::EffectRemoved(value) => Ok(MagicEventKind::EffectRemoved {
            effect: decode_entity(required(value.effect, "effect_removed.effect")?)?,
            before: Box::new(decode_effect(required(
                value.before,
                "effect_removed.before",
            )?)?),
        }),
        Kind::RegenerationShieldUsed(value) => Ok(MagicEventKind::RegenerationShieldUsed {
            effect: decode_entity(required(value.effect, "regeneration_shield_used.effect")?)?,
            before: Box::new(decode_effect(required(
                value.before,
                "regeneration_shield_used.before",
            )?)?),
        }),
        Kind::EffectChanged(value) => Ok(MagicEventKind::EffectChanged {
            effect: decode_entity(required(value.effect, "effect_changed.effect")?)?,
            before: Box::new(decode_effect(required(
                value.before,
                "effect_changed.before",
            )?)?),
            after: Box::new(decode_effect(required(
                value.after,
                "effect_changed.after",
            )?)?),
        }),
        Kind::RelationCreated(value) => decode_relation(value).map(MagicEventKind::RelationCreated),
        Kind::RelationRemoved(value) => Ok(MagicEventKind::RelationRemoved {
            relation: decode_entity(required(value.relation, "relation_removed.relation")?)?,
            before: decode_relation(required(value.before, "relation_removed.before")?)?,
        }),
        Kind::FlowChanged(value) => decode_flow_change(value),
        Kind::ExecutionChanged(value) => Ok(MagicEventKind::ExecutionChanged {
            game: decode_game_id(value.game, "game")?,
            before: Box::new(decode_execution(
                required(value.before, "execution_changed.before")?,
                match_id,
            )?),
            after: Box::new(decode_execution(
                required(value.after, "execution_changed.after")?,
                match_id,
            )?),
        }),
        Kind::SchedulerChanged(value) => Ok(MagicEventKind::SchedulerChanged {
            before: decode_scheduler(required(value.before, "scheduler_changed.before")?)?,
            after: decode_scheduler(required(value.after, "scheduler_changed.after")?)?,
        }),
        Kind::MatchStatusChanged(value) => Ok(MagicEventKind::MatchStatusChanged {
            before: decode_match_status(required(value.before, "match_status_changed.before")?)?,
            after: decode_match_status(required(value.after, "match_status_changed.after")?)?,
        }),
        Kind::ZoneChanged(_)
        | Kind::ObjectCreated(_)
        | Kind::ManaChanged(_)
        | Kind::LifeChanged(_)
        | Kind::TurnUsageChanged(_)
        | Kind::ParticipationChanged(_)
        | Kind::PermanentChanged(_)
        | Kind::DamageChanged(_)
        | Kind::ObjectCounterChanged(_)
        | Kind::PlayerCounterChanged(_)
        | Kind::TeamCounterChanged(_)
        | Kind::EffectCreated(_)
        | Kind::PlayerDesignationsChanged(_)
        | Kind::DamageDealt(_)
        | Kind::CardsDrawn(_)
        | Kind::TeamParticipationChanged(_)
        | Kind::RegionShuffled(_)
        | Kind::FailedDrawAttemptsChanged(_)
        | Kind::ComponentOwnerChanged(_)
        | Kind::CardSpecialized(_)
        | Kind::RegionRandomSelection(_)
        | Kind::ObjectKnowledgeGranted(_)
        | Kind::CopyStateChanged(_)
        | Kind::StackChoicesChanged(_)
        | Kind::SpellControllerChanged(_)
        | Kind::RegionReordered(_)
        | Kind::FaceStateChanged(_)
        | Kind::RandomOutcome(_)
        | Kind::ObjectCoinFlip(_)
        | Kind::ObjectDesignationsChanged(_)
        | Kind::ObjectInformationCaptured(_)
        | Kind::RulesHistoryChanged(_)
        | Kind::RulesHistoryAppended(_)
        | Kind::SpeedChanged(_)
        | Kind::InherentAbilityRemoved(_)
        | Kind::ObjectsMerged(_)
        | Kind::DungeonProgressChanged(_)
        | Kind::EvidenceCollected(_)
        | Kind::CardsLookedAt(_)
        | Kind::Surveilled(_)
        | Kind::KeywordActionPerformed(_)
        | Kind::RoomFullyUnlocked(_)
        | Kind::RoomDoorsUnlocked(_) => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "control_mutation.kind",
        )),
    }
}

fn decode_object_designations(
    value: wire::ObjectDesignationsChanged,
) -> Result<MagicEventKind, WireError> {
    Ok(MagicEventKind::ObjectDesignationsChanged {
        object: decode_object_id(required(
            value.object,
            "object_designations_changed.object",
        )?)?,
        before: required(value.before, "object_designations_changed.before")?
            .values
            .into_iter()
            .map(super::super::decode_designation)
            .collect::<Result<_, _>>()?,
        after: required(value.after, "object_designations_changed.after")?
            .values
            .into_iter()
            .map(super::super::decode_designation)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn decode_region_shuffle(
    value: wire::RegionShuffled,
    match_id: MatchId,
) -> Result<RegionShuffleEvent, WireError> {
    Ok(RegionShuffleEvent {
        game: decode_game_id(value.game, "shuffle.game")?,
        region: decode_region_id(value.region, "shuffle.region")?,
        excluded: value
            .excluded
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        before: value
            .before
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        after: value
            .after
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        before_identity_epoch: value.before_identity_epoch,
        after_identity_epoch: value.after_identity_epoch,
        rng_before: super::super::execution::decode_rng(
            required(value.rng_before, "shuffle.rng_before")?,
            match_id,
        )?,
        rng_after: super::super::execution::decode_rng(
            required(value.rng_after, "shuffle.rng_after")?,
            match_id,
        )?,
        draws: value
            .draws
            .into_iter()
            .map(decode_random_draw)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn decode_region_reorder(
    value: wire::RegionReordered,
) -> Result<RegionReorderEvent, WireError> {
    bounded(value.before.len(), "reorder.before")?;
    bounded(value.after.len(), "reorder.after")?;
    bounded(value.affected.len(), "reorder.affected")?;
    Ok(RegionReorderEvent {
        game: decode_game_id(value.game, "reorder.game")?,
        region: decode_region_id(value.region, "reorder.region")?,
        before: value
            .before
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        after: value
            .after
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        affected: value
            .affected
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        before_identity_epoch: value.before_identity_epoch,
        after_identity_epoch: value.after_identity_epoch,
    })
}

pub(crate) fn decode_region_random_selection(
    value: wire::RegionRandomSelection,
    match_id: MatchId,
) -> Result<RegionRandomSelectionEvent, WireError> {
    bounded(value.candidates.len(), "random_selection.candidates")?;
    bounded(value.selected.len(), "random_selection.selected")?;
    bounded(value.draws.len(), "random_selection.draws")?;
    Ok(RegionRandomSelectionEvent {
        game: decode_game_id(value.game, "random_selection.game")?,
        region: decode_region_id(value.region, "random_selection.region")?,
        candidates: value
            .candidates
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        selected: value
            .selected
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        rng_before: super::super::execution::decode_rng(
            required(value.rng_before, "random_selection.rng_before")?,
            match_id,
        )?,
        rng_after: super::super::execution::decode_rng(
            required(value.rng_after, "random_selection.rng_after")?,
            match_id,
        )?,
        draws: value
            .draws
            .into_iter()
            .map(decode_random_draw)
            .collect::<Result<_, _>>()?,
    })
}

pub(super) fn decode_random_outcome(
    value: wire::RandomOutcome,
    match_id: MatchId,
) -> Result<RandomOutcomeEvent, WireError> {
    Ok(RandomOutcomeEvent {
        game: decode_game_id(value.game, "random_outcome.game")?,
        rng_before: super::super::execution::decode_rng(
            required(value.rng_before, "random_outcome.rng_before")?,
            match_id,
        )?,
        rng_after: super::super::execution::decode_rng(
            required(value.rng_after, "random_outcome.rng_after")?,
            match_id,
        )?,
        draw: decode_random_draw(required(value.draw, "random_outcome.draw")?)?,
    })
}

pub(super) fn decode_random_draw(value: wire::RandomDraw) -> Result<RngDraw, WireError> {
    Ok(RngDraw {
        algorithm: decode_rng_algorithm(value.algorithm, "shuffle.draw.algorithm")?,
        domain: value.domain,
        result: value.result,
        before_word: join_u128(value.before_position_low, value.before_position_high),
        after_word: join_u128(value.after_position_low, value.after_position_high),
    })
}

pub(super) fn join_u128(low: u64, high: u64) -> u128 {
    u128::from(low) | (u128::from(high) << 64)
}

pub(crate) fn decode_damage_event(value: wire::DamageEvent) -> Result<DamageEvent, WireError> {
    if value.assignments.is_empty() && value.prevention.is_empty() {
        return Err(WireError::new(
            super::super::WireErrorKind::EmptyCollection,
            "damage.assignments",
        ));
    }
    bounded(value.assignments.len(), "damage.assignments")?;
    bounded(value.prevention.len(), "damage.prevention")?;
    bounded(value.results.len(), "damage.results")?;
    let mut previous = None;
    let results = value
        .results
        .into_iter()
        .map(|result| {
            let game = decode_game_id(result.game, "damage.results.game")?;
            let player = decode_player(required(result.player, "damage.results.player")?);
            let key = (game, player);
            if result.amount < 0 || previous.is_some_and(|prior| prior >= key) {
                return Err(WireError::new(
                    super::super::WireErrorKind::InvalidDomain,
                    "damage.results",
                ));
            }
            previous = Some(key);
            Ok(crate::state::DamageLifeLoss {
                game,
                player,
                amount: result.amount.into(),
            })
        })
        .collect::<Result<_, WireError>>()?;
    let mut prevention_effects = BTreeSet::new();
    Ok(DamageEvent {
        results,
        assignments: value
            .assignments
            .into_iter()
            .map(decode_damage_assignment)
            .collect::<Result<_, _>>()?,
        prevention: value
            .prevention
            .into_iter()
            .map(|result| {
                if let Some(receipt) = result.receipt {
                    if result.effect.is_some()
                        || result.prevented != 0
                        || result.shield_before != 0
                        || result.shield_after != 0
                    {
                        return Err(WireError::new(
                            super::super::WireErrorKind::InvalidDomain,
                            "damage.prevention.receipt",
                        ));
                    }
                    let parsed = crate::state::PreventedDamageReceipt {
                        source: decode_reference(required(
                            receipt.source,
                            "damage.prevention.source",
                        )?)?,
                        recipient: decode_damage_recipient(required(
                            receipt.recipient,
                            "damage.prevention.recipient",
                        )?)?,
                        by: receipt.by.map(decode_reference).transpose()?,
                    };
                    if parsed.amount().get() <= 0 {
                        return Err(WireError::new(
                            super::super::WireErrorKind::OutOfRange,
                            "damage.prevention.receipt",
                        ));
                    }
                    return Ok(crate::state::DamagePrevention::Receipt(Box::new(parsed)));
                }
                if result.prevented <= 0
                    || result.shield_after < 0
                    || result.shield_before.checked_sub(result.shield_after)
                        != Some(result.prevented)
                {
                    return Err(WireError::new(
                        super::super::WireErrorKind::OutOfRange,
                        "damage.prevention",
                    ));
                }
                let effect = decode_entity(required(result.effect, "damage.prevention.effect")?)?;
                if !prevention_effects.insert(effect) {
                    return Err(WireError::new(
                        super::super::WireErrorKind::DuplicateKey,
                        "damage.prevention.effect",
                    ));
                }
                Ok(crate::state::DamagePrevention::Shield(
                    crate::state::DamagePreventionResult {
                        effect,
                        prevented: result.prevented.into(),
                        shield_before: result.shield_before.into(),
                        shield_after: result.shield_after.into(),
                    },
                ))
            })
            .collect::<Result<_, WireError>>()?,
    })
}

pub(super) fn decode_damage_assignment(
    value: wire::DamageSourceAssignment,
) -> Result<DamageSourceAssignment, WireError> {
    if value.recipients.is_empty() {
        return Err(WireError::new(
            super::super::WireErrorKind::EmptyCollection,
            "damage.recipients",
        ));
    }
    bounded(value.recipients.len(), "damage.recipients")?;
    let assignment = DamageSourceAssignment {
        source: decode_reference(required(value.source, "damage.source")?)?,
        combat: value.combat,
        deathtouch: value.deathtouch,
        infect: value
            .infect
            .map(|value| {
                bounded(value.creatures.len(), "damage.infect.creatures")?;
                let creatures = value
                    .creatures
                    .into_iter()
                    .map(decode_entity)
                    .collect::<Result<Vec<_>, _>>()?;
                bounded(
                    value.spared_creatures.len(),
                    "damage.infect.spared_creatures",
                )?;
                bounded(value.spared_players.len(), "damage.infect.spared_players")?;
                bounded(
                    value.counted_creatures.len(),
                    "damage.infect.counted_creatures",
                )?;
                Ok(crate::state::InfectDamage {
                    creatures_only: value.creatures_only,
                    creatures,
                    spared_creatures: value
                        .spared_creatures
                        .into_iter()
                        .map(decode_entity)
                        .collect::<Result<_, _>>()?,
                    spared_players: value
                        .spared_players
                        .into_iter()
                        .map(decode_player)
                        .collect(),
                    counted_creatures: value
                        .counted_creatures
                        .into_iter()
                        .map(|counted| {
                            let object = required(counted.object, "damage.infect.counted.object")?;
                            Ok((
                                decode_entity(object)?,
                                crate::state::GameInt::new(counted.counters),
                            ))
                        })
                        .collect::<Result<_, _>>()?,
                })
            })
            .transpose()?,
        recipients: value
            .recipients
            .into_iter()
            .map(decode_damage_recipient)
            .collect::<Result<_, _>>()?,
        exceptions: crate::state::DamageExceptions {
            keeps_loyalty: decode_exceptions(value.keeps_loyalty, "damage.keeps_loyalty")?,
            keeps_defense: decode_exceptions(value.keeps_defense, "damage.keeps_defense")?,
            unmarked: decode_exceptions(value.unmarked, "damage.unmarked")?,
        },
    };
    if !assignment.infect_recipients_are_valid() {
        return Err(WireError::new(
            WireErrorKind::InvalidTarget,
            "damage.infect.creatures",
        ));
    }
    Ok(assignment)
}

fn decode_exceptions(
    objects: Vec<wire::EntityId>,
    field: &'static str,
) -> Result<Vec<vizier_core::ObjectId>, WireError> {
    bounded(objects.len(), field)?;
    objects.into_iter().map(decode_entity).collect()
}

pub(super) fn decode_damage_recipient(
    value: wire::DamageRecipient,
) -> Result<DamageRecipient, WireError> {
    use wire::damage_recipient::Kind;
    match required(value.kind, "damage.recipient.kind")? {
        Kind::Player(value) => Ok(DamageRecipient::Player {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "damage.recipient.player")?),
            amount: value.amount.into(),
        }),
        Kind::Object(value) => Ok(DamageRecipient::Object {
            object: decode_object_id(required(value.object, "damage.recipient.object")?)?,
            amount: value.amount.into(),
        }),
    }
}

pub(super) fn decode_flow_change(
    value: wire::FlowValueChanged,
) -> Result<MagicEventKind, WireError> {
    use wire::flow_value_changed::Values;
    let game = decode_game_id(value.game, "flow_changed.game")?;
    let flow = decode_entity(required(value.flow, "flow_changed.flow")?)?;
    match required(value.values, "flow_changed.values")? {
        Values::Priority(value) => Ok(MagicEventKind::PriorityChanged {
            game,
            flow,
            before: decode_priority(required(value.before, "priority_changed.before")?)?,
            after: decode_priority(required(value.after, "priority_changed.after")?)?,
        }),
        Values::Turn(value) => Ok(MagicEventKind::TurnChanged {
            game,
            flow,
            before: decode_turn(required(value.before, "turn_changed.before")?)?,
            after: decode_turn(required(value.after, "turn_changed.after")?)?,
        }),
        Values::Combat(value) => Ok(MagicEventKind::CombatChanged {
            game,
            flow,
            before: value
                .before
                .map(decode_combat)
                .transpose()?
                .map(vizier_core::Shared::new),
            after: value
                .after
                .map(decode_combat)
                .transpose()?
                .map(vizier_core::Shared::new),
        }),
        Values::PendingTriggers(value) => Ok(MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: decode_trigger_list(required(value.before, "triggers_changed.before")?)?,
            after: decode_trigger_list(required(value.after, "triggers_changed.after")?)?,
        }),
        Values::StackResolving(value) => Ok(MagicEventKind::StackResolvingChanged {
            game,
            flow,
            observed_start: value.observed_start.map(crate::state::Timestamp),
            observed_draw_floor: value.observed_draw_floor,
            illegal_slots: value.illegal_slots,
            before: required(value.before, "stack_resolving.before")?
                .value
                .map(decode_object_id)
                .transpose()?,
            after: required(value.after, "stack_resolving.after")?
                .value
                .map(decode_object_id)
                .transpose()?,
        }),
        Values::Status(value) => Ok(MagicEventKind::FlowStatusChanged {
            game,
            flow,
            before: decode_flow_status(required(value.before, "flow_status.before")?)?,
            after: decode_flow_status(required(value.after, "flow_status.after")?)?,
        }),
    }
}

pub(super) fn decode_trigger_list(
    value: wire::TriggerList,
) -> Result<VecDeque<crate::state::PendingTrigger>, WireError> {
    value
        .values
        .into_iter()
        .map(decode_pending_trigger)
        .collect()
}

pub(crate) fn encode_zone_batch(value: &ZoneChangeBatch) -> wire::ZoneChangeBatch {
    let ZoneChangeBatch {
        game,
        simultaneous,
        transitions,
        relations,
        records,
        entry_attachment,
    } = value;
    wire::ZoneChangeBatch {
        game: Some(encode_game_id(*game)),
        simultaneous: *simultaneous,
        transitions: transitions.iter().map(encode_zone_transition).collect(),
        relations: relations.iter().map(encode_relation_transition).collect(),
        records: records.iter().map(encode_record_transition).collect(),
        entry_attachment: entry_attachment.as_deref().map(encode_relation),
    }
}
pub(crate) fn decode_zone_batch(
    value: wire::ZoneChangeBatch,
) -> Result<ZoneChangeBatch, WireError> {
    if value.transitions.is_empty() {
        return Err(WireError::new(
            super::super::WireErrorKind::EmptyCollection,
            "zone_change.transitions",
        ));
    }
    Ok(ZoneChangeBatch {
        game: decode_game_id(value.game, "game")?,
        simultaneous: value.simultaneous,
        transitions: value
            .transitions
            .into_iter()
            .map(decode_zone_transition)
            .collect::<Result<_, _>>()?,
        relations: value
            .relations
            .into_iter()
            .map(decode_relation_transition)
            .collect::<Result<_, _>>()?,
        records: value
            .records
            .into_iter()
            .map(decode_record_transition)
            .collect::<Result<_, _>>()?,
        entry_attachment: value
            .entry_attachment
            .map(decode_relation)
            .transpose()?
            .map(Box::new),
    })
}
pub(super) fn encode_zone_transition(value: &ZoneTransition) -> wire::ZoneTransition {
    let ZoneTransition {
        old_object,
        successors,
        from,
        last_known,
        reason,
        library_placement,
        battlefield_actor,
    } = value;
    wire::ZoneTransition {
        old_object: Some(encode_object_id(*old_object)),
        successors: successors.iter().map(encode_zone_successor).collect(),
        from: Some(encode_zone_position(*from)),
        last_known: Some(encode_lki(last_known)),
        reason: Some(encode_zone_move_reason(*reason)),
        library_placement: library_placement.map(super::library_placement::encode),
        battlefield_actor: battlefield_actor.map(encode_player),
    }
}
pub(super) fn decode_zone_transition(
    value: wire::ZoneTransition,
) -> Result<ZoneTransition, WireError> {
    Ok(ZoneTransition {
        old_object: decode_object_id(required(value.old_object, "zone_transition.old_object")?)?,
        successors: value
            .successors
            .into_iter()
            .map(decode_zone_successor)
            .collect::<Result<_, _>>()?,
        from: decode_zone_position(required(value.from, "zone_transition.from")?)?,
        last_known: decode_lki(required(value.last_known, "zone_transition.last_known")?)?,
        reason: decode_zone_move_reason(required(value.reason, "zone_transition.reason")?)?,
        battlefield_actor: value.battlefield_actor.map(decode_player),
        library_placement: value
            .library_placement
            .map(super::library_placement::decode)
            .transpose()?,
    })
}

pub(super) fn encode_zone_move_reason(value: ZoneMoveReason) -> wire::ZoneMoveReason {
    use wire::zone_move_reason::Kind;
    wire::ZoneMoveReason {
        kind: Some(match value {
            ZoneMoveReason::Ordinary => Kind::Ordinary(wire::Empty {}),
            ZoneMoveReason::Discard(cause) => Kind::Discard(match cause {
                DiscardCause::Effect => wire::DiscardCause::Effect as i32,
                DiscardCause::Cost => wire::DiscardCause::Cost as i32,
                DiscardCause::Cycling => wire::DiscardCause::Cycling as i32,
                DiscardCause::TurnBased => wire::DiscardCause::TurnBased as i32,
            }),
            ZoneMoveReason::Sacrifice => Kind::Sacrifice(wire::Empty {}),
            ZoneMoveReason::Exploit(source) => Kind::Exploit(encode_object_id(source)),
            ZoneMoveReason::Mill => Kind::Mill(wire::Empty {}),
            ZoneMoveReason::DeclinedMadness => Kind::DeclinedMadness(wire::Empty {}),
            ZoneMoveReason::RetainedDraw => Kind::RetainedDraw(wire::Empty {}),
        }),
    }
}

#[cfg(test)]
#[test]
fn retained_draw_reason_round_trip_requires_a_known_tag() {
    use prost::Message;
    let reason = ZoneMoveReason::RetainedDraw;
    assert_eq!(
        decode_zone_move_reason(encode_zone_move_reason(reason)).unwrap(),
        reason
    );
    // An unknown oneof arm must not default to an ordinary zone change.
    let unknown = wire::ZoneMoveReason::decode(&[0x7a, 0][..]).unwrap();
    assert!(decode_zone_move_reason(unknown).is_err());
}

pub(super) fn decode_zone_move_reason(
    value: wire::ZoneMoveReason,
) -> Result<ZoneMoveReason, WireError> {
    use wire::zone_move_reason::Kind;
    match required(value.kind, "zone_move_reason.kind")? {
        Kind::Ordinary(_) => Ok(ZoneMoveReason::Ordinary),
        Kind::Sacrifice(_) => Ok(ZoneMoveReason::Sacrifice),
        Kind::Exploit(source) => Ok(ZoneMoveReason::Exploit(decode_object_id(source)?)),
        Kind::Mill(_) => Ok(ZoneMoveReason::Mill),
        Kind::DeclinedMadness(_) => Ok(ZoneMoveReason::DeclinedMadness),
        Kind::RetainedDraw(_) => Ok(ZoneMoveReason::RetainedDraw),
        Kind::Discard(value) => match wire::DiscardCause::try_from(value).ok() {
            Some(wire::DiscardCause::Effect) => Ok(ZoneMoveReason::Discard(DiscardCause::Effect)),
            Some(wire::DiscardCause::Cost) => Ok(ZoneMoveReason::Discard(DiscardCause::Cost)),
            Some(wire::DiscardCause::Cycling) => Ok(ZoneMoveReason::Discard(DiscardCause::Cycling)),
            Some(wire::DiscardCause::TurnBased) => {
                Ok(ZoneMoveReason::Discard(DiscardCause::TurnBased))
            }
            Some(wire::DiscardCause::Unspecified) | None => Err(WireError::new(
                WireErrorKind::UnknownEnum,
                "zone_move_reason.discard",
            )),
        },
    }
}

pub(super) fn encode_zone_successor(value: &ZoneSuccessor) -> wire::ZoneSuccessor {
    let ZoneSuccessor {
        component_lineage,
        object,
        to,
    } = value;
    wire::ZoneSuccessor {
        component_lineage: component_lineage
            .iter()
            .copied()
            .map(encode_component_id)
            .collect(),
        object: Some(encode_object(object)),
        to: Some(encode_zone_position(*to)),
    }
}

pub(super) fn decode_zone_successor(
    value: wire::ZoneSuccessor,
) -> Result<ZoneSuccessor, WireError> {
    Ok(ZoneSuccessor {
        component_lineage: value
            .component_lineage
            .into_iter()
            .map(|value| decode_component_id(Some(value), "zone_successor.component_lineage"))
            .collect::<Result<_, _>>()?,
        object: decode_object(required(value.object, "zone_successor.object")?)?,
        to: decode_zone_position(required(value.to, "zone_successor.to")?)?,
    })
}

pub(super) fn encode_zone_position(value: ZonePosition) -> wire::ZonePosition {
    let ZonePosition { location, index } = value;
    wire::ZonePosition {
        location: Some(encode_location(location)),
        index,
    }
}

pub(super) fn decode_zone_position(value: wire::ZonePosition) -> Result<ZonePosition, WireError> {
    Ok(ZonePosition {
        location: decode_location(required(value.location, "zone_position.location")?)?,
        index: value.index,
    })
}

pub(super) fn encode_relation_transition(value: &RelationTransition) -> wire::RelationTransition {
    let RelationTransition {
        old_relation,
        before,
        new_relation,
    } = value;
    wire::RelationTransition {
        old_relation: Some(encode_entity(*old_relation)),
        before: Some(encode_relation(before)),
        new_relation: new_relation.as_ref().map(encode_relation),
    }
}

#[allow(
    clippy::large_types_passed_by_value,
    reason = "Protobuf decode intentionally consumes owned fields"
)]
pub(super) fn decode_relation_transition(
    value: wire::RelationTransition,
) -> Result<RelationTransition, WireError> {
    Ok(RelationTransition {
        old_relation: decode_entity(required(value.old_relation, "relation_transition.old")?)?,
        before: decode_relation(required(value.before, "relation_transition.before")?)?,
        new_relation: value.new_relation.map(decode_relation).transpose()?,
    })
}

pub(super) fn encode_record_transition(value: &RecordTransition) -> wire::RecordTransition {
    let RecordTransition {
        record,
        before,
        after,
    } = value;
    wire::RecordTransition {
        record: Some(encode_record_id(*record)),
        before: Some(encode_record(before)),
        after: Some(encode_record(after)),
    }
}

pub(super) fn decode_record_transition(
    value: wire::RecordTransition,
) -> Result<RecordTransition, WireError> {
    Ok(RecordTransition {
        record: decode_record_id(value.record, "record_transition.record")?,
        before: decode_record(required(value.before, "record_transition.before")?)?,
        after: decode_record(required(value.after, "record_transition.after")?)?,
    })
}
pub(crate) fn encode_placement(value: RegionPlacement) -> wire::RegionPlacement {
    use wire::region_placement::Kind;
    wire::RegionPlacement {
        kind: Some(match value {
            RegionPlacement::Top => Kind::Top(wire::Empty {}),
            RegionPlacement::Bottom => Kind::Bottom(wire::Empty {}),
            RegionPlacement::Position(value) => Kind::Position(value),
        }),
    }
}
pub(crate) fn decode_placement(value: wire::RegionPlacement) -> Result<RegionPlacement, WireError> {
    use wire::region_placement::Kind;
    match required(value.kind, "placement.kind")? {
        Kind::Top(_) => Ok(RegionPlacement::Top),
        Kind::Bottom(_) => Ok(RegionPlacement::Bottom),
        Kind::Position(value) => Ok(RegionPlacement::Position(value)),
    }
}

fn decode_objects_merged(value: wire::ObjectsMerged) -> Result<MagicEventKind, WireError> {
    Ok(MagicEventKind::ObjectsMerged {
        target: decode_object_id(required(value.target, "objects_merged.target")?)?,
        over: value.over,
        spell: decode_zone_batch(required(value.spell, "objects_merged.spell")?)?,
    })
}

fn decode_player_designations(
    value: wire::PlayerDesignationsChanged,
) -> Result<MagicEventKind, WireError> {
    Ok(MagicEventKind::PlayerDesignationsChanged {
        game: decode_game_id(value.game, "game")?,
        player: decode_player(required(
            value.player,
            "player_designations_changed.player",
        )?),
        before: required(value.before, "player_designations_changed.before")?
            .values
            .into_iter()
            .map(super::super::decode_designation)
            .collect::<Result<_, _>>()?,
        after: required(value.after, "player_designations_changed.after")?
            .values
            .into_iter()
            .map(super::super::decode_designation)
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
#[test]
fn surveil_counts_round_trip_without_card_identities() {
    let game = crate::state::GameInstanceId::from_index(1);
    let player = vizier_core::PlayerId(2);
    let match_id = MatchId([52; 16]);
    for looked in [0, 1, 2] {
        let event = MagicEventKind::Surveilled {
            game,
            player,
            requested: 2,
            looked,
        };
        let encoded = super::encode_event_kind(&event);
        assert_eq!(decode_event_kind(encoded, match_id).unwrap(), event);
    }
    let invalid = wire::MagicEventKind {
        kind: Some(wire::magic_event_kind::Kind::Surveilled(wire::Surveilled {
            game: Some(encode_game_id(game)),
            player: Some(super::encode_player(player)),
            requested: 1,
            looked: 2,
        })),
    };
    assert!(decode_event_kind(invalid, match_id).is_err());
}

#[cfg(test)]
#[test]
fn look_count_round_trips_without_card_identities() {
    let game = crate::state::GameInstanceId::from_index(1);
    let player = vizier_core::PlayerId(2);
    let match_id = MatchId([53; 16]);
    let looked = MagicEventKind::CardsLookedAt {
        game,
        player,
        count: 1,
    };
    assert_eq!(
        decode_event_kind(super::encode_event_kind(&looked), match_id).unwrap(),
        looked
    );
    let invalid = MagicEventKind::CardsLookedAt {
        game,
        player,
        count: 0,
    };
    assert!(decode_event_kind(super::encode_event_kind(&invalid), match_id).is_err());
}
