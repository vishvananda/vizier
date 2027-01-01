//! Stable capture operands; unknown numeric tags remain refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{ArtifactError, Decoder, Encoder, unknown};
use crate::{ReplicateCost, SquadCost, TriggerCapture};

pub(super) fn encode(encoder: &mut Encoder, capture: &TriggerCapture) {
    encoder.u8(capture.tag());
    match capture {
        TriggerCapture::ReplicatePayments(ReplicateCost::Mana(cost))
        | TriggerCapture::SquadPayments(SquadCost::Mana(cost)) => encoder.u32(cost.index()),
        TriggerCapture::ReplicatePayments(
            ReplicateCost::Energy(count) | ReplicateCost::Casualty(count),
        )
        | TriggerCapture::SquadPayments(SquadCost::ExileGraveyard(count)) => encoder.u16(*count),
        TriggerCapture::PriorQualifiedCasts(casts) => encoder.u8(casts.qualifier.tag()),
        TriggerCapture::ReplicatePayments(ReplicateCost::SpellMana)
        | TriggerCapture::TimesKicked
        | TriggerCapture::ExploitedBySource
        | TriggerCapture::EnlistedCreature
        | TriggerCapture::ActivatedObject
        | TriggerCapture::ZoneChangeSuccessor
        | TriggerCapture::ActivePlayerUntappedLandsAtTurnStart
        | TriggerCapture::DamagedBySourceThisTurnDied
        | TriggerCapture::LifeLost
        | TriggerCapture::LifeGained
        | TriggerCapture::DefendingPlayer
        | TriggerCapture::GiftRecipient
        | TriggerCapture::PriorSpellsCastThisTurn
        | TriggerCapture::ActivatedStackAbility
        | TriggerCapture::PaidCounterAmount
        | TriggerCapture::SpellManaSpent
        | TriggerCapture::SpellColorsSpent
        | TriggerCapture::SpellColoredManaSpent
        | TriggerCapture::ConspirePaid
        | TriggerCapture::SourceCastFromHand
        | TriggerCapture::SourceZoneChangeSuccessor
        | TriggerCapture::ZoneChangePredecessor
        | TriggerCapture::DamageRecipientObject
        | TriggerCapture::StepAttachedObject
        | TriggerCapture::BattlefieldEntryActor
        | TriggerCapture::DrawingPlayer
        | TriggerCapture::BattlefieldEntryController
        | TriggerCapture::DiscardCauseController
        | TriggerCapture::DiscardingPlayer
        | TriggerCapture::SpellCaster
        | TriggerCapture::EventMembers
        | TriggerCapture::BlockPairMembers
        | TriggerCapture::AttackingPlayer => {}
    }
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<TriggerCapture, ArtifactError> {
    match decoder.u8()? {
        14 => Ok(crate::TriggerCapture::SquadPayments(
            crate::SquadCost::Mana(crate::CostExprId::from_index(decoder.u32()?)),
        )),
        15 => Ok(crate::TriggerCapture::SquadPayments(
            crate::SquadCost::ExileGraveyard(decoder.u16()?),
        )),
        17 => Ok(crate::TriggerCapture::ConspirePaid),
        135 => Ok(crate::TriggerCapture::ReplicatePayments(
            crate::ReplicateCost::Casualty(decoder.u16()?),
        )),
        94 => Ok(crate::TriggerCapture::ReplicatePayments(
            crate::ReplicateCost::SpellMana,
        )),
        11 => Ok(crate::TriggerCapture::ReplicatePayments(
            crate::ReplicateCost::Mana(crate::CostExprId::from_index(decoder.u32()?)),
        )),
        21 => Ok(crate::TriggerCapture::ActivatedStackAbility),
        23 => Ok(crate::TriggerCapture::AttackingPlayer),
        19 => Ok(crate::TriggerCapture::PaidCounterAmount),
        22 => Ok(crate::TriggerCapture::SourceZoneChangeSuccessor),
        24 => Ok(crate::TriggerCapture::DamageRecipientObject),
        25 => Ok(crate::TriggerCapture::StepAttachedObject),
        26 => Ok(crate::TriggerCapture::BattlefieldEntryActor),
        27 => Ok(crate::TriggerCapture::SpellCaster),
        28 => Ok(crate::TriggerCapture::DrawingPlayer),
        29 => Ok(crate::TriggerCapture::BattlefieldEntryController),
        30 => Ok(crate::TriggerCapture::LifeGained),
        31 => Ok(crate::TriggerCapture::DiscardingPlayer),
        33 => Ok(crate::TriggerCapture::EventMembers),
        34 => Ok(crate::TriggerCapture::BlockPairMembers),
        37 => Ok(crate::TriggerCapture::DiscardCauseController),
        20 => Ok(crate::TriggerCapture::ReplicatePayments(
            crate::ReplicateCost::Energy(decoder.u16()?),
        )),
        7 => Ok(crate::TriggerCapture::PriorSpellsCastThisTurn),
        tag @ (35 | 36) => {
            let qualifier = decoder.u8()?;
            Ok(crate::TriggerCapture::PriorQualifiedCasts(
                crate::PriorCasts {
                    qualifier: crate::SpellCastQualifier::from_tag(qualifier)
                        .ok_or_else(|| unknown("cast qualifier", qualifier))?,
                    by_you: tag == 36,
                },
            ))
        }
        18 => Ok(crate::TriggerCapture::SpellManaSpent),
        114 => Ok(crate::TriggerCapture::SpellColorsSpent),
        115 => Ok(crate::TriggerCapture::SpellColoredManaSpent),
        8 => Ok(crate::TriggerCapture::GiftRecipient),
        9 => Ok(crate::TriggerCapture::ExploitedBySource),
        10 => Ok(crate::TriggerCapture::TimesKicked),
        12 => Ok(crate::TriggerCapture::SourceCastFromHand),
        16 => Ok(crate::TriggerCapture::EnlistedCreature),
        5 => Ok(crate::TriggerCapture::ActivatedObject),
        6 => Ok(crate::TriggerCapture::ZoneChangeSuccessor),
        13 => Ok(crate::TriggerCapture::ZoneChangePredecessor),
        1 => Ok(crate::TriggerCapture::ActivePlayerUntappedLandsAtTurnStart),
        2 => Ok(crate::TriggerCapture::DamagedBySourceThisTurnDied),
        3 => Ok(crate::TriggerCapture::LifeLost),
        4 => Ok(crate::TriggerCapture::DefendingPlayer),
        tag => Err(unknown("trigger capture", tag)),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn replicate_operands_roundtrip_with_stable_mana_tag_and_unknown_refusal() {
        attacking_player_capture_uses_a_stable_roundtrip_tag();
        crate::rules_text::vocabulary_characteristic_subtype_tests::spirit_characteristic_subtype_round_trips_with_new_stable_tag();
        crate::rules_text::vocabulary_characteristic_subtype_tests::symbiote_characteristic_subtype_round_trips_with_new_stable_tag();
        for (capture, expected) in [
            (
                TriggerCapture::ReplicatePayments(ReplicateCost::Mana(
                    crate::CostExprId::from_index(7),
                )),
                vec![11, 7, 0, 0, 0],
            ),
            (
                TriggerCapture::ReplicatePayments(ReplicateCost::Energy(3)),
                vec![20, 3, 0],
            ),
            (
                TriggerCapture::ReplicatePayments(ReplicateCost::Energy(5)),
                vec![20, 5, 0],
            ),
            (TriggerCapture::StepAttachedObject, vec![25]),
            (TriggerCapture::BattlefieldEntryActor, vec![26]),
            (TriggerCapture::SpellCaster, vec![27]),
            (TriggerCapture::DrawingPlayer, vec![28]),
            (TriggerCapture::BattlefieldEntryController, vec![29]),
            (TriggerCapture::LifeGained, vec![30]),
            (TriggerCapture::DiscardingPlayer, vec![31]),
            (TriggerCapture::EventMembers, vec![33]),
            (TriggerCapture::BlockPairMembers, vec![34]),
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, &capture);
            let bytes = encoder.finish();
            assert_eq!(bytes, expected);
            assert_eq!(decode(&mut Decoder::new(&bytes).unwrap()).unwrap(), capture);
        }
        for bytes in [
            &[0][..],
            &[32][..],
            &[35][..],
            &[255][..],
            &[20, 3][..],
            &[11, 7][..],
        ] {
            assert!(decode(&mut Decoder::new(bytes).unwrap()).is_err());
        }
    }

    #[test]
    fn discard_cause_controller_preserves_distinct_tag() {
        let capture = TriggerCapture::DiscardCauseController;
        let mut encoder = Encoder::default();
        encode(&mut encoder, &capture);
        let bytes = encoder.finish();
        assert_eq!(bytes, vec![37]);
        assert_eq!(decode(&mut Decoder::new(&bytes).unwrap()).unwrap(), capture);
        assert!(decode(&mut Decoder::new(&[255]).unwrap()).is_err());
    }

    fn attacking_player_capture_uses_a_stable_roundtrip_tag() {
        let capture = TriggerCapture::AttackingPlayer;
        assert_eq!(capture.tag(), 23);
        let mut encoder = Encoder::default();
        encode(&mut encoder, &capture);
        let bytes = encoder.finish();
        assert_eq!(bytes, [23]);
        assert_eq!(decode(&mut Decoder::new(&bytes).unwrap()).unwrap(), capture);
        assert!(decode(&mut Decoder::new(&[255]).unwrap()).is_err());
    }
}
