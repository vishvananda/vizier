//! Retained per-attacker defender declarations.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AttackBand, MagicCommand, ObjectId, WireError, decode_object_id, decode_player,
    encode_object_id, encode_player, private, required,
};
use vizier_core::PlayerId;

pub(super) fn encode(
    attackers: &[ObjectId],
    defender: PlayerId,
    bands: &[AttackBand],
    attacker_defenders: &[crate::AttackerDefender],
) -> private::StoredDeclareAttackers {
    private::StoredDeclareAttackers {
        attacker_defenders: attacker_defenders
            .iter()
            .map(|choice| private::StoredAttackerDefender {
                attacker: Some(encode_object_id(choice.attacker)),
                defender: Some(super::super::encode_defender(&choice.defender)),
            })
            .collect(),
        attackers: attackers.iter().copied().map(encode_object_id).collect(),
        defender: Some(encode_player(defender)),
        bands: bands
            .iter()
            .map(|AttackBand { attackers }| private::StoredAttackBand {
                attackers: attackers.iter().copied().map(encode_object_id).collect(),
            })
            .collect(),
    }
}

pub(super) fn decode(value: private::StoredDeclareAttackers) -> Result<MagicCommand, WireError> {
    Ok(MagicCommand::DeclareAttackers {
        attacker_defenders: value
            .attacker_defenders
            .into_iter()
            .map(|choice| {
                Ok(vizier_magic::AttackerDefender {
                    attacker: decode_object_id(required(
                        choice.attacker,
                        "attack.defender.attacker",
                    )?)?,
                    defender: super::super::decode_defender(required(
                        choice.defender,
                        "attack.defender",
                    )?)?,
                })
            })
            .collect::<Result<_, WireError>>()?,
        attackers: value
            .attackers
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        defender: decode_player(required(value.defender, "stored.attackers.defender")?),
        bands: value
            .bands
            .into_iter()
            .map(|band| {
                Ok(AttackBand {
                    attackers: band
                        .attackers
                        .into_iter()
                        .map(decode_object_id)
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}
