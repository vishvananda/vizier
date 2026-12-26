//! Validated serialization of player speed and inherent rule abilities.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, WireErrorKind, decode_player, decode_trigger_id, decode_turn_id, encode_player,
    encode_trigger_id, encode_turn_id, required,
};
use crate::state::{InherentAbilityKind, InherentAbilityState, PlayerSpeed};

pub(super) fn decode_visible_speed(value: u32, triggered: bool) -> Result<u8, WireError> {
    let speed = u8::try_from(value)
        .map_err(|_| WireError::new(WireErrorKind::InvalidDomain, "visible_player.speed"))?;
    if speed > 4 || (speed == 0 && triggered) {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "visible_player.speed",
        ));
    }
    Ok(speed)
}

pub(super) fn encode_speed(speed: PlayerSpeed) -> wire::PlayerSpeed {
    wire::PlayerSpeed {
        value: u32::from(speed.value),
        triggered_turn: speed.triggered_turn.map(encode_turn_id),
    }
}
pub(super) fn decode_speed(value: wire::PlayerSpeed) -> Result<PlayerSpeed, WireError> {
    let speed = PlayerSpeed {
        value: u8::try_from(value.value)
            .map_err(|_| WireError::new(WireErrorKind::InvalidDomain, "speed.value"))?,
        triggered_turn: value
            .triggered_turn
            .map(|v| decode_turn_id(Some(v), "speed.triggered_turn"))
            .transpose()?,
    };
    if !speed.is_valid() {
        return Err(WireError::new(WireErrorKind::InvalidDomain, "speed"));
    }
    Ok(speed)
}
pub(super) const fn encode_kind(kind: InherentAbilityKind) -> i32 {
    match kind {
        InherentAbilityKind::IncreaseSpeed => 1,
        InherentAbilityKind::MonarchDraw => 2,
        InherentAbilityKind::MonarchTransfer => 3,
        InherentAbilityKind::TakeInitiative(_) => 4,
        InherentAbilityKind::VentureIntoUndercity => 5,
        InherentAbilityKind::Radiation => 6,
        InherentAbilityKind::Planeswalking => 86,
    }
}
pub(super) fn encode_kind_player(kind: InherentAbilityKind) -> Option<core::PlayerId> {
    match kind {
        InherentAbilityKind::TakeInitiative(player) => Some(encode_player(player)),
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::MonarchDraw
        | InherentAbilityKind::MonarchTransfer
        | InherentAbilityKind::VentureIntoUndercity
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking => None,
    }
}
#[cfg(test)]
pub(super) fn decode_kind(kind: i32) -> Result<InherentAbilityKind, WireError> {
    decode_kind_player(kind, None)
}
pub(super) fn decode_kind_player(
    kind: i32,
    player: Option<core::PlayerId>,
) -> Result<InherentAbilityKind, WireError> {
    match (kind, player) {
        (1, None) => Ok(InherentAbilityKind::IncreaseSpeed),
        (2, None) => Ok(InherentAbilityKind::MonarchDraw),
        (3, None) => Ok(InherentAbilityKind::MonarchTransfer),
        (4, Some(player)) => Ok(InherentAbilityKind::TakeInitiative(decode_player(player))),
        (5, None) => Ok(InherentAbilityKind::VentureIntoUndercity),
        (6, None) => Ok(InherentAbilityKind::Radiation),
        (86, None) => Ok(InherentAbilityKind::Planeswalking),
        _ => Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "inherent_ability.kind",
        )),
    }
}
pub(super) fn encode_ability(value: &InherentAbilityState) -> wire::InherentAbilityState {
    wire::InherentAbilityState {
        controller: Some(encode_player(value.controller)),
        trigger: Some(encode_trigger_id(value.trigger)),
        kind: encode_kind(value.kind),
        subject: value.subject.as_ref().map(super::encode_reference),
        recipient: encode_kind_player(value.kind),
        created_by: Some(core::EventSeq {
            value: value.created_by.0,
        }),
    }
}
pub(super) fn decode_ability(
    value: wire::InherentAbilityState,
) -> Result<InherentAbilityState, WireError> {
    let kind = decode_kind_player(value.kind, value.recipient)?;
    let subject = value.subject.map(super::decode_reference).transpose()?;
    if kind.requires_subject() != subject.is_some() {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "inherent_ability.subject",
        ));
    }
    Ok(InherentAbilityState {
        controller: decode_player(required(value.controller, "inherent_ability.controller")?),
        trigger: decode_trigger_id(value.trigger, "inherent_ability.trigger")?,
        kind,
        subject,
        created_by: vizier_core::EventSeq(
            required(value.created_by, "inherent_ability.created_by")?.value,
        ),
    })
}

use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn decode_speed_changed(
    value: wire::SpeedChanged,
) -> Result<crate::state::MagicEventKind, WireError> {
    Ok(crate::state::MagicEventKind::SpeedChanged {
        game: super::decode_game_id(value.game, "speed.game")?,
        player: decode_player(required(value.player, "speed.player")?),
        before: decode_speed(required(value.before, "speed.before")?)?,
        after: decode_speed(required(value.after, "speed.after")?)?,
    })
}

pub(super) fn encode_event(
    value: &crate::state::MagicEventKind,
) -> Option<wire::magic_event_kind::Kind> {
    use crate::state::MagicEventKind;
    use wire::magic_event_kind::Kind;
    match value {
        MagicEventKind::InherentAbilityRemoved { object } => {
            Some(Kind::InherentAbilityRemoved(super::encode_object(object)))
        }
        MagicEventKind::SpeedChanged {
            game,
            player,
            before,
            after,
        } => Some(Kind::SpeedChanged(wire::SpeedChanged {
            game: Some(super::encode_game_id(*game)),
            player: Some(encode_player(*player)),
            before: Some(encode_speed(*before)),
            after: Some(encode_speed(*after)),
        })),
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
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
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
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
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::MatchStatusChanged { .. } => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn speed_and_inherent_ability_round_trip_and_reject_invalid_domains() {
        super::monarch_tests::monarch_abilities_round_trip_and_refuse_malformed_recipients();
        for value in 0..=4 {
            let speed = PlayerSpeed {
                value,
                triggered_turn: (value > 0).then_some(crate::state::TurnId(7)),
            };
            assert_eq!(decode_speed(encode_speed(speed)).unwrap(), speed);
        }
        for value in [5, 256, u32::MAX] {
            assert!(
                decode_speed(wire::PlayerSpeed {
                    value,
                    triggered_turn: None
                })
                .is_err()
            );
        }
        assert!(
            decode_speed(wire::PlayerSpeed {
                value: 0,
                triggered_turn: Some(encode_turn_id(crate::state::TurnId(7)))
            })
            .is_err()
        );
        let ability = InherentAbilityState {
            controller: vizier_core::PlayerId(2),
            trigger: crate::state::TriggerId(9),
            kind: InherentAbilityKind::IncreaseSpeed,
            subject: None,
            created_by: vizier_core::EventSeq(11),
        };
        assert_eq!(decode_ability(encode_ability(&ability)).unwrap(), ability);
        for kind in [0, 7, i32::MAX] {
            assert!(decode_kind(kind).is_err());
        }
    }
}

#[cfg(test)]
mod monarch_tests {
    use super::*;
    pub(crate) fn monarch_abilities_round_trip_and_refuse_malformed_recipients() {
        for kind in [
            InherentAbilityKind::MonarchDraw,
            InherentAbilityKind::MonarchTransfer,
        ] {
            let subject = kind
                .requires_subject()
                .then_some(crate::state::ObjectReference::Live(
                    vizier_core::ObjectId::from_parts(1, 1),
                ));
            let ability = InherentAbilityState {
                controller: vizier_core::PlayerId(1),
                trigger: crate::state::TriggerId(2),
                kind,
                subject,
                created_by: vizier_core::EventSeq(3),
            };
            assert_eq!(decode_ability(encode_ability(&ability)).unwrap(), ability);
            let mut invalid = encode_ability(&ability);
            invalid.subject = if kind.requires_subject() {
                None
            } else {
                Some(super::super::encode_reference(
                    &crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(1, 1)),
                ))
            };
            assert!(decode_ability(invalid).is_err());
        }
        assert!(decode_kind(99).is_err());
    }
}
