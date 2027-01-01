#![forbid(clippy::wildcard_enum_match_arm)]
//! Frozen zone-move operands use the same typed role and designation codecs as state.
use super::super::{
    WireError, decode_counters, decode_designation, decode_location, decode_object_id,
    encode_counters, encode_designation, encode_location, encode_object_id, required,
};
use crate::state::{DiscardCause, RuleTag, ZoneChangeRequest, ZoneDestination, ZoneMoveReason};
use vizier_protocol::vizier::mtg::{private::v2 as private, v2 as wire};

const UNCARRIED: u32 = u32::MAX;

pub(super) fn encode(value: &ZoneChangeRequest) -> private::PendingZoneChange {
    private::PendingZoneChange {
        object: Some(encode_object_id(value.object)),
        battlefield_actor: value.battlefield_actor.map(super::super::encode_player),
        completed_cast: value.completed_cast,
        graveyard_cast_grant: value.graveyard_cast_grant.map(|grant| {
            private::PendingGraveyardCastGrant {
                source: Some(encode_object_id(grant.source)),
                ability: Some(super::super::encode_ability_definition_id(grant.ability)),
            }
        }),
        r#move: match &value.destination {
            ZoneDestination::Retire => None,
            ZoneDestination::Move {
                game,
                location,
                placement,
                role,
                counters,
                copy,
                face,
            } => Some(private::PendingZoneDestination {
                game: game.index(),
                location: Some(encode_location(*location)),
                placement: Some(super::super::event::encode_placement(*placement)),
                role: Some(super::super::object::encode_role(role)),
                counters: encode_counters(counters),
                copy: copy.as_deref().map(super::super::object::encode_copy_state),
                face: face.map(vizier_content_magic::FaceDefId::index),
            }),
        },
        // A request with a used permission is a paid cast. Its plan is applied
        // in the command that pays, and a plan that would ask an entry
        // question is refused, so no checkpoint holds one. It has no field:
        // write a reason that the decoder refuses, so that a new path cannot
        // give the permission back without an error.
        reason: match value.reason {
            ZoneMoveReason::Ordinary => 0,
            ZoneMoveReason::Sacrifice => 1,
            ZoneMoveReason::Discard(_) => 2,
            ZoneMoveReason::Exploit(_) => 3,
            ZoneMoveReason::Mill => 4,
            ZoneMoveReason::DeclinedMadness => 5,
            // Draw receipts are committed only by the draw procedure.
            ZoneMoveReason::RetainedDraw => UNCARRIED,
        }
        .max(value.used_rule.map_or(0, |_| UNCARRIED))
        // Replacement bodies are local to the atomic departure. A frozen
        // pre-move request cannot carry an already elected replacement.
        .max(match value.exile_body {
            Some(
                crate::state::ExileBody::DelayedReturn(_) | crate::state::ExileBody::Static(..),
            ) => UNCARRIED,
            None => 0,
        }),
        discard_cause: match value.reason {
            ZoneMoveReason::Discard(cause) => encode_cause(cause),
            ZoneMoveReason::Ordinary
            | ZoneMoveReason::Sacrifice
            | ZoneMoveReason::Exploit(_)
            | ZoneMoveReason::Mill
            | ZoneMoveReason::RetainedDraw
            | ZoneMoveReason::DeclinedMadness => 0,
        },
        exploit_source: match value.reason {
            ZoneMoveReason::Exploit(source) => Some(encode_object_id(source)),
            ZoneMoveReason::Ordinary
            | ZoneMoveReason::Sacrifice
            | ZoneMoveReason::Discard(_)
            | ZoneMoveReason::Mill
            | ZoneMoveReason::RetainedDraw
            | ZoneMoveReason::DeclinedMadness => None,
        },
        library_placement: value
            .library_placement
            .map(super::super::event::library_placement::encode),
        face: value.face.map(vizier_content_magic::FaceDefId::index),
        has_face_down: value.face_down.is_some(),
        face_down: value.face_down.flatten().map(|tag| tag.0),
        has_cast_method: value.cast_method.is_some(),
        cast_method: value.cast_method.flatten().map(|tag| tag.0),
        chosen_split_face: value
            .chosen_split_face
            .map(vizier_content_magic::FaceDefId::index),
        entering_designations: value
            .entering_designations
            .iter()
            .map(encode_designation)
            .collect(),
        entry_host: value.entry_host.as_ref().map(super::super::encode_target),
        entry_host_among: value
            .entry_host_among
            .as_ref()
            .map(|hosts| private::PendingEntryHosts {
                object: hosts.iter().copied().map(encode_object_id).collect(),
            }),
    }
}

pub(super) fn decode(value: private::PendingZoneChange) -> Result<ZoneChangeRequest, WireError> {
    if (value.reason != 3 && value.exploit_source.is_some())
        || (value.reason == 3 && value.discard_cause != 0)
        || (!value.has_face_down && value.face_down.is_some())
        || (!value.has_cast_method && value.cast_method.is_some())
        || (!value.completed_cast && value.graveyard_cast_grant.is_some())
    {
        return Err(super::invalid());
    }
    let request = ZoneChangeRequest {
        object: decode_object_id(required(value.object, "entry.object")?)?,
        battlefield_actor: value.battlefield_actor.map(super::super::decode_player),
        completed_cast: value.completed_cast,
        used_rule: None,
        graveyard_cast_grant: value
            .graveyard_cast_grant
            .map(|grant| {
                Ok(crate::state::GraveyardCastGrant {
                    source: decode_object_id(required(
                        grant.source,
                        "entry.graveyard_grant.source",
                    )?)?,
                    ability: super::super::decode_ability_definition_id(
                        grant.ability,
                        "entry.graveyard_grant.ability",
                    )?,
                })
            })
            .transpose()?,
        destination: match value.r#move {
            None => ZoneDestination::Retire,
            Some(destination) => ZoneDestination::Move {
                game: crate::state::GameInstanceId::from_index(destination.game),
                location: decode_location(required(destination.location, "entry.location")?)?,
                placement: super::super::event::decode_placement(required(
                    destination.placement,
                    "entry.placement",
                )?)?,
                role: Box::new(super::super::object::decode_role(required(
                    destination.role,
                    "entry.role",
                )?)?),
                counters: decode_counters(destination.counters)?,
                copy: destination
                    .copy
                    .map(super::super::object::decode_copy_state)
                    .transpose()?
                    .map(Box::new),
                face: destination
                    .face
                    .map(vizier_content_magic::FaceDefId::from_index),
            },
        },
        reason: match value.reason {
            0 => ZoneMoveReason::Ordinary,
            1 => ZoneMoveReason::Sacrifice,
            2 => ZoneMoveReason::Discard(decode_cause(value.discard_cause)?),
            3 => ZoneMoveReason::Exploit(decode_object_id(required(
                value.exploit_source,
                "entry.exploit_source",
            )?)?),
            4 => ZoneMoveReason::Mill,
            5 => ZoneMoveReason::DeclinedMadness,
            _ => return Err(super::invalid()),
        },
        library_placement: value
            .library_placement
            .map(super::super::event::library_placement::decode)
            .transpose()?,
        face: value.face.map(vizier_content_magic::FaceDefId::from_index),
        face_down: value.has_face_down.then(|| value.face_down.map(RuleTag)),
        cast_method: value
            .has_cast_method
            .then(|| value.cast_method.map(RuleTag)),
        chosen_split_face: value
            .chosen_split_face
            .map(vizier_content_magic::FaceDefId::from_index),
        entering_designations: value
            .entering_designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<_, _>>()?,
        entry_host: value
            .entry_host
            .map(super::super::decode_target)
            .transpose()?,
        entry_host_among: value
            .entry_host_among
            .map(|hosts| {
                hosts
                    .object
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?,
        // A pending request is an entry. Only an exile carries a record mark,
        // and only the move of a resolved spell arms epic.
        resolved_epic: false,
        exiled_with: None,
        exile_body: None,
        // Only the construction of a root restores a card.
        restoration: false,
    };
    if request.completed_cast
        && !matches!(&request.destination, ZoneDestination::Move { role, .. }
            if matches!(role.as_ref(), crate::state::ObjectRole::Spell(_)))
    {
        return Err(super::invalid());
    }
    Ok(request)
}

pub(super) fn encode_cause(value: DiscardCause) -> i32 {
    match value {
        DiscardCause::Effect => wire::DiscardCause::Effect as i32,
        DiscardCause::Cost => wire::DiscardCause::Cost as i32,
        DiscardCause::Cycling => wire::DiscardCause::Cycling as i32,
        DiscardCause::TurnBased => wire::DiscardCause::TurnBased as i32,
    }
}
pub(super) fn decode_cause(value: i32) -> Result<DiscardCause, WireError> {
    match wire::DiscardCause::try_from(value) {
        Ok(wire::DiscardCause::Effect) => Ok(DiscardCause::Effect),
        Ok(wire::DiscardCause::Cost) => Ok(DiscardCause::Cost),
        Ok(wire::DiscardCause::Cycling) => Ok(DiscardCause::Cycling),
        Ok(wire::DiscardCause::TurnBased) => Ok(DiscardCause::TurnBased),
        Ok(wire::DiscardCause::Unspecified) | Err(_) => Err(super::invalid()),
    }
}

#[cfg(test)]
#[path = "evaluation_entry_integer_zone_exploit_tests.rs"]
pub(super) mod exploit_tests;
