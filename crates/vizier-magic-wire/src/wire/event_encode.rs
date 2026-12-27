#![forbid(clippy::wildcard_enum_match_arm)]
use super::collect_evidence::encode as collection_event;
use vizier_magic::state::{DamagePrevention, DamagePreventionResult, DamageSourceAssignment};

use super::{
    DamageEvent, DamageRecipient, MagicEventKind, RandomOutcomeEvent, RegionRandomSelectionEvent,
    RegionReorderEvent, RegionShuffleEvent, RngDraw, VecDeque, encode_choices, encode_combat,
    encode_component_id, encode_component_owner, encode_copy_state, encode_counter_kind_id,
    encode_damage, encode_designation, encode_effect, encode_entity, encode_execution, encode_face,
    encode_flow_status, encode_game_id, encode_mana, encode_match_status, encode_object,
    encode_object_grant, encode_object_id, encode_participation, encode_pending_trigger,
    encode_permanent, encode_placement, encode_player, encode_priority, encode_reference,
    encode_region_id, encode_relation, encode_rng_algorithm, encode_scheduler, encode_team_id,
    encode_team_participation, encode_turn, encode_turn_usage, encode_zone_batch, wire,
};

pub(crate) fn encode_event_kind(value: &MagicEventKind) -> wire::MagicEventKind {
    wire::MagicEventKind {
        kind: Some(
            super::speed::encode_event(value).unwrap_or_else(|| encode_standard_event(value)),
        ),
    }
}

fn encode_standard_event(value: &MagicEventKind) -> wire::magic_event_kind::Kind {
    use wire::magic_event_kind::Kind;
    match value {
        MagicEventKind::RoomDoorsUnlocked {
            game,
            room,
            player,
            before,
            after,
        } => Kind::RoomDoorsUnlocked(wire::RoomDoorsUnlocked {
            game: Some(encode_game_id(*game)),
            room: Some(encode_object_id(*room)),
            player: Some(encode_player(*player)),
            before: Some(wire::DesignationList {
                values: before.iter().map(encode_designation).collect(),
            }),
            after: Some(wire::DesignationList {
                values: after.iter().map(encode_designation).collect(),
            }),
        }),
        MagicEventKind::RoomFullyUnlocked { game, room, player } => {
            wire::magic_event_kind::Kind::RoomFullyUnlocked(wire::RoomFullyUnlocked {
                game: Some(super::encode_game_id(*game)),
                room: Some(super::encode_object_id(*room)),
                player: Some(super::encode_player(*player)),
            })
        }
        MagicEventKind::EvidenceCollected { .. } => collection_event(value),
        MagicEventKind::CardsLookedAt {
            game,
            player,
            count,
        } => Kind::CardsLookedAt(wire::CardsLookedAt {
            game: Some(super::encode_game_id(*game)),
            player: Some(super::encode_player(*player)),
            count: *count,
        }),
        MagicEventKind::KeywordActionPerformed {
            game,
            player,
            action,
            amount,
            object,
            other,
        } => Kind::KeywordActionPerformed(wire::KeywordActionPerformed {
            game: Some(super::encode_game_id(*game)),
            player: Some(super::encode_player(*player)),
            action: u32::from(action.tag()),
            amount: *amount,
            object: object.map(super::encode_object_id),
            other: other.map(super::encode_object_id),
        }),
        MagicEventKind::Surveilled {
            game,
            player,
            requested,
            looked,
        } => Kind::Surveilled(wire::Surveilled {
            game: Some(super::encode_game_id(*game)),
            player: Some(super::encode_player(*player)),
            requested: *requested,
            looked: *looked,
        }),
        MagicEventKind::SpeedChanged { .. } | MagicEventKind::InherentAbilityRemoved { .. } => {
            unreachable!("speed events encoded above")
        }
        MagicEventKind::ObjectInformationCaptured(value) => {
            Kind::ObjectInformationCaptured(super::encode_lki(value))
        }
        MagicEventKind::RegionShuffled(value) => Kind::RegionShuffled(encode_region_shuffle(value)),
        MagicEventKind::RegionReordered(value) => {
            Kind::RegionReordered(encode_region_reorder(value))
        }
        MagicEventKind::RegionRandomSelection(value) => {
            Kind::RegionRandomSelection(encode_region_random_selection(value))
        }
        MagicEventKind::RandomOutcome(value) => Kind::RandomOutcome(encode_random_outcome(value)),
        MagicEventKind::ObjectCoinFlip(value) => Kind::ObjectCoinFlip(wire::ObjectCoinFlip {
            random: Some(encode_random_outcome(&value.random)),
            player: Some(encode_player(value.player)),
            object: Some(encode_object_id(value.object)),
            ordinal: u32::from(value.ordinal),
            called: None,
        }),
        MagicEventKind::CalledCoinFlip(value) => Kind::ObjectCoinFlip(wire::ObjectCoinFlip {
            random: Some(encode_random_outcome(&value.random)),
            player: Some(encode_player(value.player)),
            object: None,
            ordinal: 0,
            called: Some(wire::CalledCoinResult {
                call_heads: value.call_heads,
                ordinal: value.ordinal,
            }),
        }),
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => encode_control_mutation(value),
        MagicEventKind::DamageDealt(value) => Kind::DamageDealt(encode_damage_event(value)),
        MagicEventKind::CardsDrawn {
            game,
            player,
            cards,
        } => Kind::CardsDrawn(wire::CardsDrawn {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            cards: Some(encode_zone_batch(cards)),
        }),
        MagicEventKind::ObjectsMerged {
            target,
            over,
            spell,
        } => Kind::ObjectsMerged(encode_objects_merged(*target, *over, spell)),
        MagicEventKind::ZoneChanged(value) => Kind::ZoneChanged(encode_zone_batch(value)),
        MagicEventKind::ObjectCreated { object, placement } => {
            Kind::ObjectCreated(wire::ObjectCreated {
                object: Some(encode_object(object)),
                placement: Some(encode_placement(*placement)),
            })
        }
        MagicEventKind::ManaChanged {
            game,
            player,
            before,
            after,
        } => Kind::ManaChanged(wire::ManaChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: before.iter().map(encode_mana).collect(),
            after: after.iter().map(encode_mana).collect(),
        }),
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } => Kind::LifeChanged(integer_changed(*game, *player, before.get(), after.get())),
        MagicEventKind::TurnUsageChanged {
            game,
            player,
            before,
            after,
        } => Kind::TurnUsageChanged(wire::TurnUsageChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: Some(encode_turn_usage(before)),
            after: Some(encode_turn_usage(after)),
        }),
        MagicEventKind::RulesHistoryChanged {
            game,
            before,
            after,
        } => Kind::RulesHistoryChanged(wire::RulesHistoryChanged {
            game: Some(encode_game_id(*game)),
            before: Some(crate::wire::encode_rules_history(before)),
            after: Some(crate::wire::encode_rules_history(after)),
        }),
        MagicEventKind::RulesHistoryAppended { game, added } => {
            Kind::RulesHistoryAppended(wire::RulesHistoryAppended {
                game: Some(encode_game_id(*game)),
                added: added.iter().map(crate::wire::encode_history_fact).collect(),
            })
        }
        MagicEventKind::FailedDrawAttemptsChanged {
            game,
            player,
            before,
            after,
        } => Kind::FailedDrawAttemptsChanged(wire::FailedDrawAttemptsChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: *before,
            after: *after,
        }),
        MagicEventKind::ParticipationChanged {
            game,
            player,
            before,
            after,
        } => Kind::ParticipationChanged(wire::ParticipationChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: Some(encode_participation(before)),
            after: Some(encode_participation(after)),
        }),
        MagicEventKind::TeamParticipationChanged {
            game,
            team,
            before,
            after,
        } => Kind::TeamParticipationChanged(wire::TeamParticipationChanged {
            game: Some(encode_game_id(*game)),
            team: Some(encode_team_id(*team)),
            before: Some(encode_team_participation(before)),
            after: Some(encode_team_participation(after)),
        }),
        MagicEventKind::PlayerDesignationsChanged {
            game,
            player,
            before,
            after,
        } => encode_player_designations(*game, *player, before, after),
        MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. } => encode_object_mutation(value),
        MagicEventKind::ComponentOwnerChanged { .. } => {
            Kind::ComponentOwnerChanged(encode_component_owner_event(value))
        }
        MagicEventKind::CardSpecialized(change) => {
            Kind::CardSpecialized(encode_specialization(*change))
        }
        MagicEventKind::ObjectKnowledgeGranted { .. } => {
            Kind::ObjectKnowledgeGranted(encode_knowledge_event(value))
        }
        MagicEventKind::PlayerCounterChanged {
            game,
            player,
            kind,
            before,
            after,
        } => Kind::PlayerCounterChanged(wire::PlayerCounterChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            kind: Some(encode_counter_kind_id(*kind)),
            before: before.get(),
            after: after.get(),
        }),
        MagicEventKind::TeamCounterChanged {
            game,
            team,
            kind,
            before,
            after,
        } => Kind::TeamCounterChanged(wire::TeamCounterChanged {
            game: Some(encode_game_id(*game)),
            team: Some(encode_team_id(*team)),
            kind: Some(encode_counter_kind_id(*kind)),
            before: before.get(),
            after: after.get(),
        }),
        MagicEventKind::EffectCreated(value) => Kind::EffectCreated(encode_effect(value)),
        MagicEventKind::EffectRemoved { effect, before } => {
            Kind::EffectRemoved(wire::EffectRemoved {
                effect: Some(encode_entity(*effect)),
                before: Some(encode_effect(before)),
            })
        }
        MagicEventKind::RegenerationShieldUsed { effect, before } => {
            Kind::RegenerationShieldUsed(wire::EffectRemoved {
                effect: Some(encode_entity(*effect)),
                before: Some(encode_effect(before)),
            })
        }
        MagicEventKind::EffectChanged {
            effect,
            before,
            after,
        } => Kind::EffectChanged(wire::EffectChanged {
            effect: Some(encode_entity(*effect)),
            before: Some(encode_effect(before)),
            after: Some(encode_effect(after)),
        }),
        MagicEventKind::RelationCreated(value) => Kind::RelationCreated(encode_relation(value)),
        MagicEventKind::RelationRemoved { relation, before } => {
            Kind::RelationRemoved(wire::RelationRemoved {
                relation: Some(encode_entity(*relation)),
                before: Some(encode_relation(before)),
            })
        }
    }
}

fn encode_object_designations(
    object: vizier_core::ObjectId,
    before: &[vizier_magic::state::DesignationState],
    after: &[vizier_magic::state::DesignationState],
) -> wire::magic_event_kind::Kind {
    wire::magic_event_kind::Kind::ObjectDesignationsChanged(wire::ObjectDesignationsChanged {
        object: Some(encode_object_id(object)),
        before: Some(wire::DesignationList {
            values: before.iter().map(encode_designation).collect(),
        }),
        after: Some(wire::DesignationList {
            values: after.iter().map(encode_designation).collect(),
        }),
    })
}

fn encode_object_mutation(value: &MagicEventKind) -> wire::magic_event_kind::Kind {
    use wire::magic_event_kind::Kind;
    match value {
        MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        } => encode_object_designations(*object, before, after),
        MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            by,
        } => Kind::ObjectCounterChanged(wire::ObjectCounterChanged {
            object: Some(encode_object_id(*object)),
            kind: Some(encode_counter_kind_id(*kind)),
            before: before.get(),
            after: after.get(),
            by: by.map(encode_player),
        }),
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by,
        } => Kind::PermanentChanged(wire::PermanentChanged {
            object: Some(encode_object_id(*object)),
            before: Some(encode_permanent(before)),
            after: Some(encode_permanent(after)),
            tapped_by: tapped_by.map(encode_player),
        }),
        MagicEventKind::CopyStateChanged {
            object,
            before,
            after,
        } => Kind::CopyStateChanged(wire::CopyStateChanged {
            object: Some(encode_object_id(*object)),
            before: before.as_deref().map(encode_copy_state),
            after: after.as_deref().map(encode_copy_state),
        }),
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        } => Kind::FaceStateChanged(wire::FaceStateChanged {
            object: Some(encode_object_id(*object)),
            before: Some(encode_face(before)),
            after: Some(encode_face(after)),
        }),
        MagicEventKind::StackChoicesChanged {
            object,
            before,
            after,
        } => Kind::StackChoicesChanged(wire::StackChoicesChanged {
            object: Some(encode_object_id(*object)),
            before: Some(encode_choices(before)),
            after: Some(encode_choices(after)),
        }),
        MagicEventKind::SpellControllerChanged {
            object,
            before,
            after,
        } => Kind::SpellControllerChanged(wire::SpellControllerChanged {
            object: Some(encode_object_id(*object)),
            before: Some(encode_player(*before)),
            after: Some(encode_player(*after)),
        }),
        MagicEventKind::DamageChanged {
            object,
            before,
            after,
        } => Kind::DamageChanged(wire::DamageChanged {
            object: Some(encode_object_id(*object)),
            before: Some(encode_damage(before)),
            after: Some(encode_damage(after)),
        }),
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => unreachable!("object mutation event"),
    }
}

fn encode_knowledge_event(value: &MagicEventKind) -> wire::ObjectKnowledgeGranted {
    let MagicEventKind::ObjectKnowledgeGranted {
        game,
        viewer,
        grants,
        observation,
    } = value
    else {
        unreachable!("knowledge event")
    };
    wire::ObjectKnowledgeGranted {
        game: Some(encode_game_id(*game)),
        viewer: Some(encode_player(*viewer)),
        grants: grants.iter().map(encode_object_grant).collect(),
        observation: match observation {
            None => wire::CardObservation::Unspecified,
            Some(crate::state::CardObservation::Looked) => wire::CardObservation::Looked,
            Some(crate::state::CardObservation::Revealed) => wire::CardObservation::Revealed,
        } as i32,
    }
}

fn encode_component_owner_event(value: &MagicEventKind) -> wire::ComponentOwnerChanged {
    let MagicEventKind::ComponentOwnerChanged {
        component,
        before,
        after,
    } = value
    else {
        unreachable!("component owner event")
    };
    wire::ComponentOwnerChanged {
        component: Some(encode_component_id(*component)),
        before: Some(encode_component_owner(*before)),
        after: Some(encode_component_owner(*after)),
    }
}

fn encode_specialization(change: crate::state::CardSpecialization) -> wire::CardSpecialized {
    let [definition_before, definition_after] = change.definitions;
    let [face_before, face_after] = change.faces;
    wire::CardSpecialized {
        object: Some(encode_object_id(change.object)),
        component: Some(encode_component_id(change.component)),
        definition_before: definition_before.index(),
        definition_after: definition_after.index(),
        face_before: face_before.index(),
        face_after: face_after.index(),
    }
}

pub(super) fn encode_region_shuffle(value: &RegionShuffleEvent) -> wire::RegionShuffled {
    let RegionShuffleEvent {
        game,
        region,
        before,
        after,
        excluded,
        before_identity_epoch,
        after_identity_epoch,
        rng_before,
        rng_after,
        draws,
    } = value;
    wire::RegionShuffled {
        game: Some(encode_game_id(*game)),
        region: Some(encode_region_id(*region)),
        excluded: excluded.iter().copied().map(encode_object_id).collect(),
        before: before.iter().copied().map(encode_object_id).collect(),
        after: after.iter().copied().map(encode_object_id).collect(),
        before_identity_epoch: *before_identity_epoch,
        after_identity_epoch: *after_identity_epoch,
        rng_before: Some(super::super::execution::encode_rng(*rng_before)),
        rng_after: Some(super::super::execution::encode_rng(*rng_after)),
        draws: draws.iter().map(encode_random_draw).collect(),
    }
}

pub(super) fn encode_region_reorder(value: &RegionReorderEvent) -> wire::RegionReordered {
    let RegionReorderEvent {
        game,
        region,
        before,
        after,
        affected,
        before_identity_epoch,
        after_identity_epoch,
    } = value;
    wire::RegionReordered {
        game: Some(encode_game_id(*game)),
        region: Some(encode_region_id(*region)),
        before: before.iter().copied().map(encode_object_id).collect(),
        after: after.iter().copied().map(encode_object_id).collect(),
        affected: affected.iter().copied().map(encode_object_id).collect(),
        before_identity_epoch: *before_identity_epoch,
        after_identity_epoch: *after_identity_epoch,
    }
}

pub(crate) fn encode_region_random_selection(
    value: &RegionRandomSelectionEvent,
) -> wire::RegionRandomSelection {
    let RegionRandomSelectionEvent {
        game,
        region,
        candidates,
        selected,
        rng_before,
        rng_after,
        draws,
    } = value;
    wire::RegionRandomSelection {
        game: Some(encode_game_id(*game)),
        region: Some(encode_region_id(*region)),
        candidates: candidates.iter().copied().map(encode_object_id).collect(),
        selected: selected.iter().copied().map(encode_object_id).collect(),
        rng_before: Some(super::super::execution::encode_rng(*rng_before)),
        rng_after: Some(super::super::execution::encode_rng(*rng_after)),
        draws: draws.iter().map(encode_random_draw).collect(),
    }
}

pub(super) fn encode_random_outcome(value: &RandomOutcomeEvent) -> wire::RandomOutcome {
    let RandomOutcomeEvent {
        game,
        rng_before,
        rng_after,
        draw,
    } = value;
    wire::RandomOutcome {
        game: Some(encode_game_id(*game)),
        rng_before: Some(super::super::execution::encode_rng(*rng_before)),
        rng_after: Some(super::super::execution::encode_rng(*rng_after)),
        draw: Some(encode_random_draw(draw)),
    }
}

pub(super) fn encode_random_draw(value: &RngDraw) -> wire::RandomDraw {
    let RngDraw {
        algorithm,
        domain,
        result,
        before_word,
        after_word,
    } = value;
    let (before_position_low, before_position_high) = split_u128(*before_word);
    let (after_position_low, after_position_high) = split_u128(*after_word);
    wire::RandomDraw {
        algorithm: encode_rng_algorithm(*algorithm),
        domain: *domain,
        result: *result,
        before_position_low,
        before_position_high,
        after_position_low,
        after_position_high,
    }
}

fn encode_entities(objects: &[vizier_core::ObjectId]) -> Vec<wire::EntityId> {
    objects.iter().copied().map(encode_entity).collect()
}

pub(super) fn split_u128(value: u128) -> (u64, u64) {
    (
        u64::try_from(value & u128::from(u64::MAX)).expect("masked value fits u64"),
        u64::try_from(value >> 64).expect("shifted value fits u64"),
    )
}

pub(crate) fn encode_damage_event(value: &DamageEvent) -> wire::DamageEvent {
    let DamageEvent {
        assignments,
        prevention,
        results,
    } = value;
    wire::DamageEvent {
        assignments: assignments
            .iter()
            .map(
                |DamageSourceAssignment {
                     source,
                     combat,
                     deathtouch,
                     infect,
                     recipients,
                     exceptions,
                 }| wire::DamageSourceAssignment {
                    keeps_loyalty: encode_entities(&exceptions.keeps_loyalty),
                    keeps_defense: encode_entities(&exceptions.keeps_defense),
                    unmarked: encode_entities(&exceptions.unmarked),
                    source: Some(encode_reference(source)),
                    combat: *combat,
                    deathtouch: *deathtouch,
                    infect: infect.as_ref().map(|value| wire::InfectDamage {
                        creatures_only: value.creatures_only,
                        creatures: value.creatures.iter().copied().map(encode_entity).collect(),
                        spared_creatures: value
                            .spared_creatures
                            .iter()
                            .copied()
                            .map(encode_entity)
                            .collect(),
                        spared_players: value
                            .spared_players
                            .iter()
                            .copied()
                            .map(encode_player)
                            .collect(),
                        counted_creatures: value
                            .counted_creatures
                            .iter()
                            .map(|(object, counters)| wire::CountedRecipient {
                                object: Some(encode_entity(*object)),
                                counters: counters.get(),
                            })
                            .collect(),
                    }),
                    recipients: recipients.iter().map(encode_damage_recipient).collect(),
                },
            )
            .collect(),
        prevention: prevention
            .iter()
            .map(|entry| match entry {
                DamagePrevention::Shield(DamagePreventionResult {
                    effect,
                    prevented,
                    shield_before,
                    shield_after,
                }) => wire::DamagePreventionResult {
                    effect: Some(encode_entity(*effect)),
                    prevented: prevented.get(),
                    shield_before: shield_before.get(),
                    shield_after: shield_after.get(),
                    receipt: None,
                },
                DamagePrevention::Receipt(receipt) => wire::DamagePreventionResult {
                    receipt: Some(wire::PreventedDamageReceipt {
                        source: Some(encode_reference(&receipt.source)),
                        recipient: Some(encode_damage_recipient(&receipt.recipient)),
                        by: receipt.by.as_ref().map(encode_reference),
                    }),
                    ..Default::default()
                },
            })
            .collect(),
        results: results
            .iter()
            .map(|result| wire::DamageLifeLoss {
                game: Some(encode_game_id(result.game)),
                player: Some(encode_player(result.player)),
                amount: result.amount.get(),
            })
            .collect(),
    }
}

pub(super) fn encode_damage_recipient(value: &DamageRecipient) -> wire::DamageRecipient {
    use wire::damage_recipient::Kind;
    wire::DamageRecipient {
        kind: Some(match value {
            DamageRecipient::Player {
                game,
                player,
                amount,
            } => Kind::Player(wire::PlayerDamageRecipient {
                game: Some(encode_game_id(*game)),
                player: Some(encode_player(*player)),
                amount: amount.get(),
            }),
            DamageRecipient::Object { object, amount } => {
                Kind::Object(wire::ObjectDamageRecipient {
                    object: Some(encode_object_id(*object)),
                    amount: amount.get(),
                })
            }
        }),
    }
}

pub(super) fn encode_control_mutation(value: &MagicEventKind) -> wire::magic_event_kind::Kind {
    use wire::magic_event_kind::Kind;
    match value {
        MagicEventKind::DungeonProgressChanged {
            game,
            player,
            before,
            after,
        } => Kind::DungeonProgressChanged(crate::wire::dungeon::encode_event(
            *game, *player, before, after,
        )),
        MagicEventKind::OpeningHandChanged {
            game,
            player,
            before,
            after,
        } => Kind::OpeningHandChanged(wire::OpeningHandChanged {
            game: Some(encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: Some(super::super::topology::encode_opening_hand(*before)),
            after: Some(super::super::topology::encode_opening_hand(*after)),
        }),
        MagicEventKind::DayNightChanged {
            game,
            before,
            after,
        } => Kind::DayNightChanged(wire::DayNightChanged {
            game: Some(encode_game_id(*game)),
            before: super::super::day_night::encode(*before),
            after: super::super::day_night::encode(*after),
        }),
        MagicEventKind::GameInstanceCreated(instance) => {
            Kind::GameInstanceCreated(super::super::state::encode_instance(instance))
        }
        MagicEventKind::GameInstanceStatusChanged {
            game,
            before,
            after,
        } => Kind::GameInstanceStatusChanged(wire::GameInstanceStatusChanged {
            game: Some(encode_game_id(*game)),
            before: Some(super::super::state::encode_instance_status(before)),
            after: Some(super::super::state::encode_instance_status(after)),
        }),
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before,
            after,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::Priority(wire::PriorityValues {
                before: Some(encode_priority(before)),
                after: Some(encode_priority(after)),
            }),
        )),
        MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::Turn(wire::TurnValues {
                before: Some(encode_turn(before)),
                after: Some(encode_turn(after)),
            }),
        )),
        MagicEventKind::CombatChanged {
            game,
            flow,
            before,
            after,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::Combat(wire::CombatValues {
                before: before.as_deref().map(encode_combat),
                after: after.as_deref().map(encode_combat),
            }),
        )),
        MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before,
            after,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::PendingTriggers(wire::TriggerValues {
                before: Some(encode_trigger_list(before)),
                after: Some(encode_trigger_list(after)),
            }),
        )),
        MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before,
            after,
            observed_start,
            observed_draw_floor,
            illegal_slots,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::StackResolving(wire::ObjectOptionValues {
                observed_start: observed_start.map(|start| start.0),
                observed_draw_floor: *observed_draw_floor,
                illegal_slots: illegal_slots.clone(),
                before: Some(wire::ObjectOption {
                    value: before.map(encode_object_id),
                }),
                after: Some(wire::ObjectOption {
                    value: after.map(encode_object_id),
                }),
            }),
        )),
        MagicEventKind::FlowStatusChanged {
            game,
            flow,
            before,
            after,
        } => Kind::FlowChanged(flow_change(
            *game,
            *flow,
            wire::flow_value_changed::Values::Status(wire::FlowStatusValues {
                before: Some(encode_flow_status(before)),
                after: Some(encode_flow_status(after)),
            }),
        )),
        MagicEventKind::ExecutionChanged {
            game,
            before,
            after,
        } => Kind::ExecutionChanged(wire::ExecutionChanged {
            game: Some(encode_game_id(*game)),
            before: Some(encode_execution(before)),
            after: Some(encode_execution(after)),
        }),
        MagicEventKind::SchedulerChanged { before, after } => {
            Kind::SchedulerChanged(wire::SchedulerChanged {
                before: Some(encode_scheduler(before)),
                after: Some(encode_scheduler(after)),
            })
        }
        MagicEventKind::MatchStatusChanged { before, after } => {
            Kind::MatchStatusChanged(wire::MatchStatusChanged {
                before: Some(encode_match_status(before)),
                after: Some(encode_match_status(after)),
            })
        }
        MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::CardSpecialized(_) => {
            unreachable!("entity mutation routed to control encoder")
        }
    }
}

pub(super) fn integer_changed(
    game: crate::state::GameInstanceId,
    player: vizier_core::PlayerId,
    before: i64,
    after: i64,
) -> wire::IntegerChanged {
    wire::IntegerChanged {
        game: Some(encode_game_id(game)),
        player: Some(encode_player(player)),
        before,
        after,
    }
}
pub(super) fn flow_change(
    game: crate::state::GameInstanceId,
    flow: crate::state::FlowId,
    values: wire::flow_value_changed::Values,
) -> wire::FlowValueChanged {
    wire::FlowValueChanged {
        game: Some(encode_game_id(game)),
        flow: Some(encode_entity(flow)),
        values: Some(values),
    }
}

pub(super) fn encode_trigger_list(
    value: &VecDeque<crate::state::PendingTrigger>,
) -> wire::TriggerList {
    wire::TriggerList {
        values: value.iter().map(encode_pending_trigger).collect(),
    }
}

fn encode_objects_merged(
    target: vizier_core::ObjectId,
    over: bool,
    spell: &vizier_magic::state::ZoneChangeBatch,
) -> wire::ObjectsMerged {
    wire::ObjectsMerged {
        target: Some(encode_object_id(target)),
        over,
        spell: Some(encode_zone_batch(spell)),
    }
}

fn encode_player_designations(
    game: crate::state::GameInstanceId,
    player: vizier_core::PlayerId,
    before: &[crate::state::DesignationState],
    after: &[crate::state::DesignationState],
) -> wire::magic_event_kind::Kind {
    use wire::magic_event_kind::Kind;
    Kind::PlayerDesignationsChanged(wire::PlayerDesignationsChanged {
        game: Some(encode_game_id(game)),
        player: Some(encode_player(player)),
        before: Some(wire::DesignationList {
            values: before.iter().map(encode_designation).collect(),
        }),
        after: Some(wire::DesignationList {
            values: after.iter().map(encode_designation).collect(),
        }),
    })
}
