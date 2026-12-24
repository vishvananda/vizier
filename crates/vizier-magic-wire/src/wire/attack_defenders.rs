#![forbid(clippy::wildcard_enum_match_arm)]

use super::{WireError, WireErrorKind, decode_player, encode_player, required};
use vizier_core::ObjectId;
use vizier_magic::state::{DefenderRef, ObjectReference};
use vizier_magic::{AttackerDefender, VisibleDefender};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

pub(super) fn encode_visible(value: VisibleDefender) -> wire::AttackDefender {
    use wire::attack_defender::Kind;
    wire::AttackDefender {
        kind: Some(match value {
            VisibleDefender::Player(player) => Kind::Player(encode_player(player)),
            VisibleDefender::Planeswalker(handle) => {
                Kind::Planeswalker(core::ViewHandle { value: handle })
            }
            VisibleDefender::Battle(handle) => Kind::Battle(core::ViewHandle { value: handle }),
        }),
    }
}

pub(super) fn decode_visible(value: wire::AttackDefender) -> Result<VisibleDefender, WireError> {
    use wire::attack_defender::Kind;
    match required(value.kind, "attack.defender.kind")? {
        Kind::Player(player) => Ok(VisibleDefender::Player(decode_player(player))),
        Kind::Planeswalker(handle) if handle.value > 0 => {
            Ok(VisibleDefender::Planeswalker(handle.value))
        }
        Kind::Planeswalker(_) => Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "attack.defender.planeswalker",
        )),
        Kind::Battle(handle) if handle.value > 0 => Ok(VisibleDefender::Battle(handle.value)),
        Kind::Battle(_) => Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "attack.defender.battle",
        )),
    }
}

pub(super) fn encode(
    value: &AttackerDefender,
    project: &impl Fn(ObjectId) -> Option<u64>,
) -> Result<wire::AttackerDefender, WireError> {
    let handle = |object| {
        project(object)
            .filter(|handle| *handle > 0)
            .ok_or_else(|| WireError::new(WireErrorKind::UnknownHandle, "attack.defender.object"))
    };
    let defender = match &value.defender {
        DefenderRef::Player(player) => VisibleDefender::Player(*player),
        DefenderRef::Planeswalker(ObjectReference::Live(object)) => {
            VisibleDefender::Planeswalker(handle(*object)?)
        }
        DefenderRef::Battle(ObjectReference::Live(object)) => {
            VisibleDefender::Battle(handle(*object)?)
        }
        DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
        | DefenderRef::Battle(ObjectReference::LastKnown(_)) => {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "attack.defender",
            ));
        }
    };
    Ok(wire::AttackerDefender {
        attacker: Some(core::ViewHandle {
            value: handle(value.attacker)?,
        }),
        defender: Some(encode_visible(defender)),
    })
}

pub(super) fn decode(
    value: wire::AttackerDefender,
    resolve: &impl Fn(u64) -> Option<ObjectId>,
) -> Result<AttackerDefender, WireError> {
    let object = |handle| {
        resolve(handle)
            .ok_or_else(|| WireError::new(WireErrorKind::UnknownHandle, "attack.defender.object"))
    };
    let attacker = object(required(value.attacker, "attack.defender.attacker")?.value)?;
    let defender = match decode_visible(required(value.defender, "attack.defender")?)? {
        VisibleDefender::Player(player) => DefenderRef::Player(player),
        VisibleDefender::Planeswalker(handle) => {
            DefenderRef::Planeswalker(ObjectReference::Live(object(handle)?))
        }
        VisibleDefender::Battle(handle) => {
            DefenderRef::Battle(ObjectReference::Live(object(handle)?))
        }
    };
    Ok(AttackerDefender { attacker, defender })
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::wire::*;
    use prost::Message;
    use vizier_core::{ObjectId, PlayerId};
    use vizier_magic::state::{CombatStage, DefenderRef, ObjectReference};
    use vizier_magic::{
        AttackerDefender, MagicCommand, VisibleAttacker, VisibleCombat, VisibleDefender,
    };
    use vizier_protocol::vizier::{mtg::private::v2 as private, mtg::v2 as wire};

    pub(crate) fn planeswalker_commands_and_views_round_trip_per_attacker_defenders() {
        let attacker = ObjectId::from_parts(3, 7);
        let other = ObjectId::from_parts(4, 2);
        let walker = ObjectId::from_parts(5, 9);
        let identities = [(attacker, 13), (other, 14), (walker, 15)];
        let project = |object| {
            identities
                .iter()
                .find(|(id, _)| *id == object)
                .map(|(_, handle)| *handle)
        };
        let resolve = |handle| {
            identities
                .iter()
                .find(|(_, value)| *value == handle)
                .map(|(id, _)| *id)
        };
        let command = MagicCommand::DeclareAttackers {
            attackers: vec![attacker, other],
            defender: PlayerId(2),
            bands: vec![],
            attacker_defenders: vec![
                AttackerDefender {
                    attacker,
                    defender: DefenderRef::Planeswalker(ObjectReference::Live(walker)),
                },
                AttackerDefender {
                    attacker: other,
                    defender: DefenderRef::Player(PlayerId(2)),
                },
            ],
        };
        let public = encode_command(&command, project).expect("public attack");
        let public = wire::MagicCommand::decode(public.encode_to_vec().as_slice())
            .expect("serialized public attack");
        assert_eq!(
            decode_command(public, resolve, &[]).expect("public decode"),
            command
        );
        let stored = encode_stored_command(&command);
        let stored = private::StoredMagicCommand::decode(stored.encode_to_vec().as_slice())
            .expect("serialized retained attack");
        assert_eq!(
            decode_stored_command(stored).expect("stored decode"),
            command
        );

        let pack = vizier_magic::CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f606","name":"Generic Loyalty Subject","layout":"normal","mana_cost":"{0}","type_line":"Planeswalker","loyalty":"5","oracle_text":"+2: You gain 1 life."}"#).expect("pack");
        let card = pack.catalog().cards[0].id;
        let engine = vizier_magic::MagicEngine::new_with_opening_hands(
            vizier_core::MatchId([60; 16]),
            [6; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
            1,
        )
        .expect("game");
        for recipient in [PlayerId(1), PlayerId(2)] {
            let mut view = engine.project(recipient);
            view.combat = Some(VisibleCombat {
                id: 7,
                stage: CombatStage::AttackersDeclared,
                defenders: vec![PlayerId(2)],
                attackers: vec![
                    VisibleAttacker {
                        attacker: 13,
                        defender: PlayerId(2),
                        band: None,
                        attack_defender: Some(VisibleDefender::Planeswalker(15)),
                    },
                    VisibleAttacker {
                        attacker: 14,
                        defender: PlayerId(2),
                        band: None,
                        attack_defender: Some(VisibleDefender::Player(PlayerId(2))),
                    },
                ],
                blockers: vec![],
            });
            let bytes = encode_view(&view, PROJECTION_EPOCH_INITIAL).encode_to_vec();
            assert_eq!(
                decode_view(
                    wire::MagicViewSnapshot::decode(bytes.as_slice()).expect("serialized view")
                )
                .expect("view decode"),
                view
            );
            view.combat.as_mut().unwrap().attackers[0].attack_defender = None;
            assert_eq!(
                decode_view(encode_view(&view, PROJECTION_EPOCH_INITIAL))
                    .expect("departed defender"),
                view
            );
        }
    }

    pub(crate) fn attack_defender_decoding_refuses_unknown_or_unissued_targets() {
        let malformed = wire::AttackDefender { kind: None };
        assert!(attack_defenders::decode_visible(malformed).is_err());
        let choice = wire::AttackerDefender {
            attacker: Some(vizier_protocol::vizier::core::v1::ViewHandle { value: 7 }),
            defender: Some(attack_defenders::encode_visible(
                VisibleDefender::Planeswalker(8),
            )),
        };
        assert!(attack_defenders::decode(choice, &|_| None).is_err());
    }
}
