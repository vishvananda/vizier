//! Stored combat assignment codecs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, private, required,
};

pub(super) fn encode_block(value: &crate::BlockAssignment) -> private::StoredBlockAssignment {
    let crate::BlockAssignment { blocker, attacker } = value;
    private::StoredBlockAssignment {
        blocker: Some(encode_object_id(*blocker)),
        attacker: Some(encode_object_id(*attacker)),
    }
}

pub(super) fn encode_combat_damage(
    value: &crate::CombatDamageChoice,
) -> private::StoredCombatDamageDivision {
    use private::stored_combat_damage_division::Recipient;
    let crate::CombatDamageChoice {
        source,
        recipient,
        amount,
    } = value;
    private::StoredCombatDamageDivision {
        source: Some(encode_object_id(*source)),
        recipient: Some(match recipient {
            crate::CombatDamageTarget::Object(object) => {
                Recipient::Object(encode_object_id(*object))
            }
            crate::CombatDamageTarget::Player(player) => Recipient::Player(encode_player(*player)),
        }),
        amount: *amount,
    }
}

pub(super) fn decode_combat_damage(
    value: private::StoredCombatDamageDivision,
) -> Result<crate::CombatDamageChoice, WireError> {
    use private::stored_combat_damage_division::Recipient;
    Ok(crate::CombatDamageChoice {
        source: decode_object_id(required(value.source, "stored.damage.source")?)?,
        recipient: match required(value.recipient, "stored.damage.recipient")? {
            Recipient::Object(object) => {
                crate::CombatDamageTarget::Object(decode_object_id(object)?)
            }
            Recipient::Player(player) => crate::CombatDamageTarget::Player(decode_player(player)),
        },
        amount: value.amount,
    })
}

pub(super) fn decode_block(
    value: private::StoredBlockAssignment,
) -> Result<crate::BlockAssignment, WireError> {
    Ok(crate::BlockAssignment {
        blocker: decode_object_id(required(value.blocker, "stored.block.blocker")?)?,
        attacker: decode_object_id(required(value.attacker, "stored.block.attacker")?)?,
    })
}
