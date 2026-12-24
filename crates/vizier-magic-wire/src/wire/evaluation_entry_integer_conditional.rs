#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{
    WireError, decode_entity, decode_object_id, decode_player, decode_reference, encode_entity,
    encode_object_id, encode_player, encode_reference, required,
};
use super::{draw, entry_integer as mutation, entry_integer_zone as zone};
use crate::state::{
    ArrivalControlLoss, AuraReanimationBinding, ConditionalZoneMoveFollowup as Followup,
    ConditionalZoneMovePlan as Plan, ResolutionMutation as Mutation,
};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(value: &Plan) -> private::PendingConditionalZoneMove {
    match value {
        Plan::Meld {
            requests,
            result,
            controller,
            attacking,
            entry_designations,
        } => private::PendingConditionalZoneMove {
            kind: 3,
            meld_requests: requests.iter().map(zone::encode).collect(),
            meld_result: result.index(),
            meld_controller: Some(super::super::encode_player(*controller)),
            meld_attacking: attacking.as_ref().map(mutation::encode_attacking),
            meld_entry_designations: entry_designations
                .iter()
                .map(super::super::encode_designation)
                .collect(),
            ..Default::default()
        },
        Plan::Single { request, then } => private::PendingConditionalZoneMove {
            kind: 1,
            request: Some(zone::encode(request)),
            then: then.iter().map(encode_followup).collect(),
            requests: Vec::new(),
            ..Default::default()
        },
        Plan::BatchWithDraws { requests } => private::PendingConditionalZoneMove {
            kind: 2,
            request: None,
            then: Vec::new(),
            requests: requests
                .iter()
                .map(|(request, instruction)| private::PendingZoneMoveWithDraw {
                    request: Some(zone::encode(request)),
                    draw: Some(draw::encode(*instruction)),
                })
                .collect(),
            ..Default::default()
        },
        Plan::AuraReanimation { request, binding } => private::PendingConditionalZoneMove {
            kind: 7,
            aura_reanimation: Some(private::PendingAuraReanimation {
                request: request.as_ref().map(zone::encode),
                effect: Some(encode_entity(binding.effect)),
                aura: Some(encode_object_id(binding.aura)),
                controller: Some(encode_player(binding.controller)),
                program: binding.program.index(),
                departure: binding.departure.index(),
            }),
            ..Default::default()
        },
        Plan::AttachOnEntry { request, host } => private::PendingConditionalZoneMove {
            kind: 8,
            request: Some(zone::encode(request)),
            attachment_host: Some(super::super::encode_target(host)),
            ..Default::default()
        },
        Plan::BatchWithControlLoss { requests, watcher } => private::PendingConditionalZoneMove {
            kind: 4,
            control_loss: Some(private::PendingArrivalControlLoss {
                requests: requests.iter().map(zone::encode).collect(),
                effect: Some(encode_entity(watcher.effect)),
                source: Some(encode_reference(&watcher.source)),
                controller: Some(encode_player(watcher.controller)),
                program: watcher.program.index(),
                ability: watcher.ability.index(),
            }),
            ..Default::default()
        },
        Plan::ConsultLibrary {
            player,
            name,
            initial_exile,
        } => private::PendingConditionalZoneMove {
            kind: 5,
            consultation: Some(private::PendingLibraryConsultation {
                player: Some(encode_player(*player)),
                name: name.index(),
                initial_exile: *initial_exile,
            }),
            ..Default::default()
        },
        Plan::NoteLinkedExilePayment { note, exile } => private::PendingConditionalZoneMove {
            kind: 6,
            linked_exile_note: Some(private::PendingLinkedExilePaymentNote {
                note: Some(super::super::encode_effect(note)),
                request: exile.as_ref().map(|(request, _)| zone::encode(request)),
                permission: exile
                    .as_ref()
                    .map(|(_, permission)| encode_entity(*permission)),
            }),
            ..Default::default()
        },
    }
}
pub(super) fn decode(
    value: private::PendingConditionalZoneMove,
    match_id: vizier_core::MatchId,
) -> Result<Plan, WireError> {
    Ok(match value.kind {
        3 => {
            if value.meld_requests.len() != 2 {
                return Err(super::invalid());
            }
            let requests = value
                .meld_requests
                .into_iter()
                .map(zone::decode)
                .collect::<Result<Vec<_>, _>>()?;
            if requests[0].object == requests[1].object {
                return Err(super::invalid());
            }
            Plan::Meld {
                requests,
                result: vizier_content_magic::CardDefId::from_index(value.meld_result),
                entry_designations: value
                    .meld_entry_designations
                    .into_iter()
                    .map(super::super::decode_designation)
                    .collect::<Result<_, _>>()?,
                controller: super::super::decode_player(required(
                    value.meld_controller,
                    "entry.meld.controller",
                )?),
                attacking: value
                    .meld_attacking
                    .map(mutation::decode_attacking)
                    .transpose()?,
            }
        }
        1 => Plan::Single {
            request: zone::decode(required(value.request, "entry.conditional.request")?)?,
            then: value
                .then
                .into_iter()
                .map(|value| decode_followup(value, match_id))
                .collect::<Result<_, _>>()?,
        },
        2 => Plan::BatchWithDraws {
            requests: value
                .requests
                .into_iter()
                .map(|row| {
                    Ok((
                        zone::decode(required(row.request, "entry.conditional.batch.request")?)?,
                        draw::decode(required(row.draw, "entry.conditional.batch.draw")?)?,
                    ))
                })
                .collect::<Result<_, WireError>>()?,
        },
        4 => {
            let watcher = required(value.control_loss, "entry.control_loss")?;
            let requests = watcher
                .requests
                .into_iter()
                .map(zone::decode)
                .collect::<Result<Vec<_>, _>>()?;
            let unique: std::collections::BTreeSet<_> =
                requests.iter().map(|request| request.object).collect();
            if requests.is_empty()
                || requests.len() != unique.len()
                || requests.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            {
                return Err(super::invalid());
            }
            Plan::BatchWithControlLoss {
                requests,
                watcher: ArrivalControlLoss {
                    effect: decode_entity(required(watcher.effect, "entry.control_loss.effect")?)?,
                    source: decode_reference(required(
                        watcher.source,
                        "entry.control_loss.source",
                    )?)?,
                    controller: decode_player(required(
                        watcher.controller,
                        "entry.control_loss.controller",
                    )?),
                    program: vizier_content_magic::ProgramId::from_index(watcher.program),
                    ability: vizier_content_magic::AbilityDefId::from_index(watcher.ability),
                },
            }
        }
        5 => {
            let consultation = required(value.consultation, "entry.conditional.consultation")?;
            Plan::ConsultLibrary {
                player: decode_player(required(consultation.player, "entry.consultation.player")?),
                name: vizier_content_magic::CardNameId::from_index(consultation.name),
                initial_exile: consultation.initial_exile,
            }
        }
        7 => {
            let plan = required(value.aura_reanimation, "entry.conditional.aura_reanimation")?;
            let aura = decode_object_id(required(plan.aura, "entry.aura_reanimation.aura")?)?;
            let request = plan.request.map(zone::decode).transpose()?;
            if request
                .as_ref()
                .is_some_and(|request| request.object == aura)
            {
                return Err(super::invalid());
            }
            Plan::AuraReanimation {
                request,
                binding: AuraReanimationBinding {
                    effect: decode_entity(required(plan.effect, "entry.aura_reanimation.effect")?)?,
                    aura,
                    controller: decode_player(required(
                        plan.controller,
                        "entry.aura_reanimation.controller",
                    )?),
                    program: vizier_content_magic::ProgramId::from_index(plan.program),
                    departure: vizier_content_magic::AbilityDefId::from_index(plan.departure),
                },
            }
        }
        8 => {
            let request = zone::decode(required(value.request, "entry.attachment.request")?)?;
            let host = super::super::decode_target(required(
                value.attachment_host,
                "entry.attachment.host",
            )?)?;
            if !matches!(
                host,
                crate::state::TargetRef::Player(_) | crate::state::TargetRef::Object(_)
            ) || host == crate::state::TargetRef::Object(request.object)
            {
                return Err(super::invalid());
            }
            Plan::AttachOnEntry { request, host }
        }
        6 => {
            let plan = required(
                value.linked_exile_note,
                "entry.conditional.linked_exile_note",
            )?;
            let note =
                super::super::decode_effect(required(plan.note, "entry.linked_exile.note")?)?;
            let exile = match (plan.request, plan.permission) {
                (Some(request), Some(permission)) => {
                    let permission = decode_entity(permission)?;
                    if permission == note.id {
                        return Err(super::invalid());
                    }
                    Some((zone::decode(request)?, permission))
                }
                (None, None) => None,
                (Some(_), None) | (None, Some(_)) => return Err(super::invalid()),
            };
            Plan::NoteLinkedExilePayment {
                note: Box::new(note),
                exile,
            }
        }
        _ => return Err(super::invalid()),
    })
}
/// The mutation kind of an attacking entry whose attacked player or
/// permanent its controller still chooses. Only a followup holds one.
const ATTACKING_CHOSEN_KIND: u32 = 17;

fn encode_followup(value: &Followup) -> private::PendingResolutionMutation {
    let placeholder =
        vizier_core::ObjectId::try_from_parts(0, 1).expect("valid placeholder generation");
    let value = match value.clone() {
        Followup::ReturnTransformed { controller } => Mutation::ReturnTransformed {
            target: placeholder,
            controller,
        },
        Followup::EnterAttacking(entry) => Mutation::EnterAttacking {
            target: placeholder,
            entry,
        },
        Followup::EnterAttackingChosen(entry) => {
            let mut encoded = mutation::encode_mutation(&Mutation::EnterAttacking {
                target: placeholder,
                entry,
            });
            encoded.kind = ATTACKING_CHOSEN_KIND;
            return encoded;
        }
        Followup::ZoneChanges(requests) => Mutation::ZoneChanges(requests),
        Followup::Draw(request) => Mutation::Draw(request),
        Followup::ReleaseLinkedExiles { source, actor } => {
            Mutation::ReleaseLinkedExiles { source, actor }
        }
        Followup::ApplyMovedObjectEffects {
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
        } => Mutation::ApplyMovedObjectEffects {
            target: placeholder,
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
        },
    };
    mutation::encode_mutation(&value)
}
fn decode_followup(
    value: private::PendingResolutionMutation,
    match_id: vizier_core::MatchId,
) -> Result<Followup, WireError> {
    if value.kind == ATTACKING_CHOSEN_KIND {
        let mut value = value;
        value.kind = 1;
        let Mutation::EnterAttacking { entry, .. } = mutation::decode_mutation(value, match_id)?
        else {
            return Err(super::invalid());
        };
        return Ok(Followup::EnterAttackingChosen(entry));
    }
    Ok(match mutation::decode_mutation(value, match_id)? {
        Mutation::ReturnTransformed { controller, .. } => {
            Followup::ReturnTransformed { controller }
        }
        Mutation::EnterAttacking { entry, .. } => Followup::EnterAttacking(entry),
        Mutation::ZoneChanges(requests) => Followup::ZoneChanges(requests),
        Mutation::Draw(request) => Followup::Draw(request),
        Mutation::ReleaseLinkedExiles { source, actor } => {
            Followup::ReleaseLinkedExiles { source, actor }
        }
        Mutation::ApplyMovedObjectEffects {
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
            ..
        } => Followup::ApplyMovedObjectEffects {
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
        },
        Mutation::RevealKnowledge(_)
        | Mutation::Events(_)
        | Mutation::Library(_)
        | Mutation::Reveal(_)
        | Mutation::MiracleReveal(_)
        | Mutation::RandomDiscard(_)
        | Mutation::ConditionalZoneMove(_)
        | Mutation::CaptureTurnStart(_)
        | Mutation::CompleteOpeningRound => return Err(super::invalid()),
    })
}
