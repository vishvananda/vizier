//! Durable uncommitted choices for simultaneous sacrifices.
use std::collections::BTreeSet;

use vizier_content_magic::simultaneous_sacrifice::SacrificePair;
use vizier_core::ObjectId;
use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::super::{
    WireError, decode_object_id, decode_player, decode_reference, encode_object_id, encode_player,
    encode_reference, required,
};
use crate::state::{
    LastKnownId, SacrificeAnswer, SacrificeDomains, SacrificePreparation,
    SimultaneousSacrificeInstruction,
};

pub(super) fn encode(
    value: &SimultaneousSacrificeInstruction,
) -> private::EvaluationSimultaneousSacrifice {
    let [first, second] = value.pair.domains;
    private::EvaluationSimultaneousSacrifice {
        player: Some(encode_player(value.player)),
        scope: u32::try_from(value.pair.scope_operand()).expect("known scope"),
        first_domain: u32::try_from(first.tag()).expect("known first domain"),
        second_domain: u32::try_from(second.tag()).expect("known second domain"),
        maximum: u32::from(value.maximum),
        preparation: value.preparation.as_ref().map(|prepared| {
            private::SimultaneousSacrificePreparation {
                players: prepared
                    .players
                    .iter()
                    .map(
                        |player| private::simultaneous_sacrifice_preparation::Participant {
                            player: Some(encode_player(player.player)),
                            first: player.candidates[0]
                                .iter()
                                .copied()
                                .map(encode_object_id)
                                .collect(),
                            second: player.candidates[1]
                                .iter()
                                .copied()
                                .map(encode_object_id)
                                .collect(),
                        },
                    )
                    .collect(),
                completed: prepared
                    .completed
                    .iter()
                    .map(
                        |answer| private::simultaneous_sacrifice_preparation::CompletedRole {
                            selected: answer.selected.as_ref().map(encode_reference),
                            newly_eligible: answer
                                .newly_eligible
                                .iter()
                                .map(|id| id.index())
                                .collect(),
                        },
                    )
                    .collect(),
            }
        }),
    }
}

pub(super) fn decode(
    value: private::EvaluationSimultaneousSacrifice,
) -> Result<SimultaneousSacrificeInstruction, WireError> {
    let maximum = u16::try_from(value.maximum)
        .ok()
        .filter(|bound| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(bound))
        .ok_or_else(super::super::invalid)?;
    let pair = SacrificePair::from_operands(
        i64::from(value.scope),
        i64::from(value.first_domain),
        i64::from(value.second_domain),
    )
    .ok_or_else(super::super::invalid)?;
    let roles = pair.role_count().ok_or_else(super::super::invalid)?;
    let slots = pair.slot_count().ok_or_else(super::super::invalid)?;
    Ok(SimultaneousSacrificeInstruction {
        player: decode_player(required(value.player, "evaluation.sacrifice.player")?),
        pair,
        maximum,
        preparation: value
            .preparation
            .map(|prepared| decode_preparation(prepared, maximum, roles, slots))
            .transpose()?,
    })
}

fn decode_preparation(
    prepared: private::SimultaneousSacrificePreparation,
    maximum: u16,
    roles: usize,
    slots: usize,
) -> Result<SacrificePreparation, WireError> {
    let invalid = super::super::invalid;
    if prepared.players.len() > usize::from(maximum)
        || prepared.completed.len() > prepared.players.len() * slots
        || prepared
            .completed
            .iter()
            .map(|row| row.newly_eligible.len())
            .fold(0usize, usize::saturating_add)
            > usize::from(maximum) * slots
        || prepared
            .players
            .iter()
            .map(|row| row.first.len().saturating_add(row.second.len()))
            .fold(0usize, usize::saturating_add)
            > usize::from(maximum) * roles
    {
        return Err(invalid());
    }
    if roles == 1
        && prepared
            .players
            .iter()
            .any(|player| !player.second.is_empty())
    {
        return Err(invalid());
    }
    let players = prepared
        .players
        .into_iter()
        .map(|row| {
            Ok(SacrificeDomains {
                player: decode_player(required(row.player, "evaluation.sacrifice.participant")?),
                candidates: [decode_unique(row.first)?, decode_unique(row.second)?],
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    if players
        .iter()
        .map(|participant| participant.player)
        .collect::<BTreeSet<_>>()
        .len()
        != players.len()
    {
        return Err(invalid());
    }
    Ok(SacrificePreparation {
        players,
        completed: prepared
            .completed
            .into_iter()
            .map(|role| {
                let newly_eligible = role
                    .newly_eligible
                    .into_iter()
                    .map(LastKnownId::from_index)
                    .collect::<Vec<_>>();
                if role.selected.is_some() && !newly_eligible.is_empty()
                    || newly_eligible.iter().collect::<BTreeSet<_>>().len() != newly_eligible.len()
                {
                    return Err(invalid());
                }
                Ok(SacrificeAnswer {
                    selected: role.selected.map(decode_reference).transpose()?,
                    newly_eligible,
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

fn decode_unique(
    objects: Vec<vizier_protocol::vizier::core::v1::ObjectId>,
) -> Result<Vec<ObjectId>, WireError> {
    let objects = objects
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    if objects.iter().collect::<BTreeSet<_>>().len() != objects.len() {
        return Err(super::super::invalid());
    }
    Ok(objects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::simultaneous_sacrifice::{SacrificeDomain, SacrificeScope};
    use vizier_core::PlayerId;

    #[test]
    fn single_domain_wire_roundtrip_rejects_unknown_and_phantom_roles() {
        let request = SimultaneousSacrificeInstruction {
            player: PlayerId(1),
            pair: SacrificePair {
                scope: SacrificeScope::Opponents,
                domains: [SacrificeDomain::Creature, SacrificeDomain::Absent],
                count: 1,
            },
            maximum: 8,
            preparation: Some(SacrificePreparation {
                players: vec![SacrificeDomains {
                    player: PlayerId(2),
                    candidates: [vec![], vec![]],
                }],
                completed: vec![SacrificeAnswer::default()],
            }),
        };
        assert_eq!(decode(encode(&request)).unwrap(), request);
        let mut nonland = request.clone();
        nonland.pair.domains[0] = SacrificeDomain::Nonland;
        let encoded = encode(&nonland);
        assert_eq!((encoded.first_domain, encoded.second_domain), (6, 0));
        assert_eq!(decode(encoded).unwrap(), nonland);
        let mut wire = encode(&request);
        wire.first_domain = 99;
        assert!(decode(wire).is_err());
        let mut wire = encode(&request);
        wire.first_domain = 0;
        assert!(decode(wire).is_err());
        let mut wire = encode(&request);
        wire.second_domain = 7;
        assert!(decode(wire).is_err());
        let mut wire = encode(&request);
        wire.scope = 99;
        assert!(decode(wire).is_err());
        let mut single = request.clone();
        single.pair.scope = SacrificeScope::Player;
        single.preparation.as_mut().unwrap().players[0].player = single.player;
        let encoded = encode(&single);
        assert_eq!(encoded.scope, 1);
        assert_eq!(decode(encoded).unwrap(), single);
        let mut wire = encode(&request);
        let phantom = ObjectId::try_from_parts(4, 1).unwrap();
        wire.preparation.as_mut().unwrap().players[0]
            .second
            .push(encode_object_id(phantom));
        assert!(decode(wire).is_err());
        let mut wire = encode(&request);
        wire.preparation
            .as_mut()
            .unwrap()
            .completed
            .push(private::simultaneous_sacrifice_preparation::CompletedRole::default());
        assert!(decode(wire).is_err());
    }

    #[test]
    fn a_counted_domain_wire_keeps_one_slot_for_each_permanent() {
        let request = SimultaneousSacrificeInstruction {
            player: PlayerId(1),
            pair: SacrificePair {
                scope: SacrificeScope::Players,
                domains: [SacrificeDomain::Land, SacrificeDomain::Absent],
                count: 3,
            },
            maximum: 8,
            preparation: Some(SacrificePreparation {
                players: vec![SacrificeDomains {
                    player: PlayerId(2),
                    candidates: [vec![], vec![]],
                }],
                completed: vec![SacrificeAnswer::default(); 3],
            }),
        };
        let wire = encode(&request);
        assert_eq!(wire.scope, 3 + 2 * 256);
        assert_eq!(decode(wire).unwrap(), request);
        let mut long = encode(&request);
        long.preparation
            .as_mut()
            .unwrap()
            .completed
            .push(private::simultaneous_sacrifice_preparation::CompletedRole::default());
        assert!(decode(long).is_err());
    }

    #[test]
    fn two_domain_wire_preserves_its_prior_roles_and_candidates() {
        let artifact_creature = ObjectId::try_from_parts(4, 1).unwrap();
        let another_creature = ObjectId::try_from_parts(7, 2).unwrap();
        let request = SimultaneousSacrificeInstruction {
            player: PlayerId(1),
            pair: SacrificePair {
                scope: SacrificeScope::Opponents,
                domains: [
                    SacrificeDomain::ArtifactCreature,
                    SacrificeDomain::NonartifactCreature,
                ],
                count: 1,
            },
            maximum: 8,
            preparation: Some(SacrificePreparation {
                players: vec![SacrificeDomains {
                    player: PlayerId(2),
                    candidates: [vec![artifact_creature], vec![another_creature]],
                }],
                completed: vec![SacrificeAnswer::default(), SacrificeAnswer::default()],
            }),
        };
        let wire = encode(&request);
        assert_eq!(
            (wire.scope, wire.first_domain, wire.second_domain),
            (2, 3, 4)
        );
        assert_eq!(decode(wire).unwrap(), request);
    }
}
