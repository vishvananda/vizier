use super::super::{ArtifactError, Decoder, Encoder};
use crate::TriggerObservationCondition;

pub(super) fn encode(
    encoder: &mut Encoder,
    condition: Option<&TriggerObservationCondition>,
) -> Result<(), ArtifactError> {
    encoder.option(condition, |encoder, condition| match condition {
        TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold) => {
            encoder.u8(20);
            encoder.i64(*threshold);
            Ok(())
        }
        TriggerObservationCondition::AttackGroup {
            minimum,
            planeswalkers,
            defenders,
        } => {
            encoder.u8(203);
            encoder.u32(u32::from(*minimum));
            encoder.bool(*planeswalkers);
            encoder.u8(defenders.tag());
            Ok(())
        }
        TriggerObservationCondition::PermanentSet(condition) => {
            super::super::permanent_condition::encode(encoder, condition)
        }
        TriggerObservationCondition::DeclaredAttackersBeside { others, host } => {
            encoder.u8(231);
            encoder.u32(u32::from(*others));
            encoder.bool(*host);
            Ok(())
        }
        TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        } => {
            encoder.u8(201);
            encoder.u32(u32::from(*minimum));
            encoder.bool(*with_source);
            Ok(())
        }
        TriggerObservationCondition::SourceHasKeyword(keyword) => {
            encoder.u8(14);
            encoder.u32(keyword.index());
            Ok(())
        }
        TriggerObservationCondition::HauntedCreatureDies => {
            encoder.u8(193);
            Ok(())
        }
        TriggerObservationCondition::FromSourceControllersZone => {
            encoder.u8(192);
            Ok(())
        }
        TriggerObservationCondition::ToSourceControllersZone => {
            encoder.u8(194);
            Ok(())
        }
        TriggerObservationCondition::SpellManaValueParity { odd } => {
            encoder.u8(16);
            encoder.bool(*odd);
            Ok(())
        }
        TriggerObservationCondition::SpellManaValueAtMost(maximum) => {
            encoder.u8(195);
            encoder.u32(*maximum);
            Ok(())
        }
        TriggerObservationCondition::SpellManaValueAtLeast(minimum) => {
            encoder.u8(198);
            encoder.u32(*minimum);
            Ok(())
        }
        TriggerObservationCondition::SpellNameInCasterGraveyard => {
            encoder.u8(235);
            Ok(())
        }
        TriggerObservationCondition::SpellCardProperty(property) => {
            encoder.u8(196);
            encoder.i64(property.runtime_tag());
            Ok(())
        }
        TriggerObservationCondition::SpellCastOutsideHand => {
            encoder.u8(21);
            Ok(())
        }
        TriggerObservationCondition::SpellCastFromHand => {
            encoder.u8(23);
            Ok(())
        }
        TriggerObservationCondition::OnlyOnceEachTurn => {
            encoder.u8(22);
            Ok(())
        }
        TriggerObservationCondition::CardPlayedFromExile => {
            encoder.u8(211);
            Ok(())
        }
        TriggerObservationCondition::CardPlayedOutsideHand => {
            encoder.u8(212);
            Ok(())
        }
        TriggerObservationCondition::CardPlayed => {
            encoder.u8(199);
            Ok(())
        }
        TriggerObservationCondition::RecipientDamageEquals(amount) => {
            encoder.u8(233);
            encoder.u32(*amount);
            Ok(())
        }
        TriggerObservationCondition::DamageEqualsToughness(predicate) => {
            encoder.u8(234);
            super::encode_target_predicate(encoder, predicate)
        }
        TriggerObservationCondition::DamagedPermanent(predicate) => {
            encoder.u8(200);
            super::encode_target_predicate(encoder, predicate)
        }
        TriggerObservationCondition::ActsOn(predicate) => {
            encoder.u8(214);
            encoder.option(predicate.as_deref(), super::encode_target_predicate)
        }
        TriggerObservationCondition::StackCause {
            kind,
            controller,
            spell,
        } => {
            encoder.u8(202);
            encoder.u8(*kind as u8);
            encoder.u8(super::trigger_controller_scope_tag(*controller));
            encoder.option(spell.as_deref(), super::encode_target_predicate)
        }
        TriggerObservationCondition::SourceSaddled => {
            encoder.u8(13);
            Ok(())
        }
        TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) => {
            encoder.u8(19);
            encoder.u32(*ordinal);
            Ok(())
        }
        TriggerObservationCondition::ManaSpentReaches(amount) => {
            encoder.u8(204);
            encoder.u32(*amount);
            Ok(())
        }
        TriggerObservationCondition::LeavesWithoutDying => {
            encoder.u8(206);
            Ok(())
        }
        TriggerObservationCondition::OriginNotBattlefield => {
            encoder.u8(207);
            Ok(())
        }
        TriggerObservationCondition::Exploited => {
            encoder.u8(208);
            Ok(())
        }
        TriggerObservationCondition::FirstAttackThisTurn => {
            encoder.u8(213);
            Ok(())
        }
        TriggerObservationCondition::FirstForObjectThisTurn => {
            encoder.u8(215);
            Ok(())
        }
        TriggerObservationCondition::CausedByOpponent => {
            encoder.u8(210);
            Ok(())
        }
        TriggerObservationCondition::CausedByOpponentToOwnZone => {
            encoder.u8(253);
            Ok(())
        }
        TriggerObservationCondition::CountersBy(scope) => {
            encoder.u8(209);
            encoder.u8(super::trigger_controller_scope_tag(*scope));
            Ok(())
        }
        TriggerObservationCondition::NotDeclaredAsAttacker => {
            encoder.u8(241);
            Ok(())
        }
        TriggerObservationCondition::LifeLostExactly(amount) => {
            encoder.u8(254);
            encoder.u32(*amount);
            Ok(())
        }
        TriggerObservationCondition::CounterTotalReaches(total) => {
            encoder.u8(205);
            encoder.u32(*total);
            Ok(())
        }
        TriggerObservationCondition::ExceptFirstDrawOfDrawStep => {
            encoder.u8(251);
            Ok(())
        }
        TriggerObservationCondition::DrawOrdinal(ordinal) => {
            encoder.u8(17);
            encoder.u32(*ordinal);
            Ok(())
        }
        TriggerObservationCondition::SpellTargetsPermanentTypes(types) => {
            encoder.u8(18);
            super::encode_ids(encoder, types)
        }
        TriggerObservationCondition::QualifiedSpellCastOrdinal { qualifier, ordinal } => {
            encoder.u8(197);
            encoder.u8(qualifier.tag());
            encoder.u32(*ordinal);
            Ok(())
        }
        TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal } => {
            encoder.u8(252);
            encoder.u8(qualifier.map_or(0, crate::SpellCastQualifier::tag));
            encoder.u32(*ordinal);
            Ok(())
        }
        TriggerObservationCondition::SpellCastOrdinal(ordinal) => {
            encoder.u8(12);
            encoder.u32(*ordinal);
            Ok(())
        }
        TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(threshold) => {
            encoder.u8(15);
            encoder.i64(*threshold);
            Ok(())
        }
    })
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
) -> Result<Option<TriggerObservationCondition>, ArtifactError> {
    decoder.option(|decoder| match decoder.u8()? {
        19 => Ok(TriggerObservationCondition::FriendlyTargetOrdinal(
            decoder.u32()?,
        )),
        20 => Ok(TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(decoder.i64()?)),
        21 => Ok(TriggerObservationCondition::SpellCastOutsideHand),
        23 => Ok(TriggerObservationCondition::SpellCastFromHand),
        231 => Ok(TriggerObservationCondition::DeclaredAttackersBeside {
            others: u16::try_from(decoder.u32()?).map_err(|_| ArtifactError::InvalidReference)?,
            host: decoder.bool()?,
        }),
        201 => Ok(TriggerObservationCondition::DeclaredAttackers {
            minimum: u16::try_from(decoder.u32()?).map_err(|_| ArtifactError::InvalidReference)?,
            with_source: decoder.bool()?,
        }),
        203 => Ok(TriggerObservationCondition::AttackGroup {
            minimum: u16::try_from(decoder.u32()?).map_err(|_| ArtifactError::InvalidReference)?,
            planeswalkers: decoder.bool()?,
            defenders: crate::AttackGroupDefenders::from_tag(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
        }),
        22 => Ok(TriggerObservationCondition::OnlyOnceEachTurn),
        199 => Ok(TriggerObservationCondition::CardPlayed),
        211 => Ok(TriggerObservationCondition::CardPlayedFromExile),
        212 => Ok(TriggerObservationCondition::CardPlayedOutsideHand),
        233 => Ok(TriggerObservationCondition::RecipientDamageEquals(
            decoder.u32()?,
        )),
        234 => Ok(TriggerObservationCondition::DamageEqualsToughness(
            Box::new(super::decode_target_predicate(decoder)?),
        )),
        200 => Ok(TriggerObservationCondition::DamagedPermanent(Box::new(
            super::decode_target_predicate(decoder)?,
        ))),
        214 => Ok(TriggerObservationCondition::ActsOn(
            decoder
                .option(super::decode_target_predicate)?
                .map(Box::new),
        )),
        202 => Ok(TriggerObservationCondition::StackCause {
            kind: crate::StackCauseKind::from_tag(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
            controller: super::decode_trigger_controller_scope(decoder.u8()?)?,
            spell: decoder
                .option(super::decode_target_predicate)?
                .map(Box::new),
        }),
        18 => Ok(TriggerObservationCondition::SpellTargetsPermanentTypes(
            super::decode_ids(decoder)?,
        )),
        193 => Ok(TriggerObservationCondition::HauntedCreatureDies),
        192 => Ok(TriggerObservationCondition::FromSourceControllersZone),
        194 => Ok(TriggerObservationCondition::ToSourceControllersZone),
        195 => Ok(TriggerObservationCondition::SpellManaValueAtMost(
            decoder.u32()?,
        )),
        198 => Ok(TriggerObservationCondition::SpellManaValueAtLeast(
            decoder.u32()?,
        )),
        235 => Ok(TriggerObservationCondition::SpellNameInCasterGraveyard),
        196 => vizier_rules::CardProperty::from_runtime_tag(decoder.i64()?)
            .map(TriggerObservationCondition::SpellCardProperty)
            .ok_or(ArtifactError::InvalidReference),
        197 => Ok(TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier: crate::SpellCastQualifier::from_tag(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
            ordinal: decoder.u32()?,
        }),
        252 => Ok(TriggerObservationCondition::TurnSpellOrdinal {
            qualifier: match decoder.u8()? {
                0 => None,
                tag => Some(
                    crate::SpellCastQualifier::from_tag(tag)
                        .ok_or(ArtifactError::InvalidReference)?,
                ),
            },
            ordinal: decoder.u32()?,
        }),
        17 => Ok(TriggerObservationCondition::DrawOrdinal(decoder.u32()?)),
        251 => Ok(TriggerObservationCondition::ExceptFirstDrawOfDrawStep),
        204 => Ok(TriggerObservationCondition::ManaSpentReaches(
            decoder.u32()?,
        )),
        206 => Ok(TriggerObservationCondition::LeavesWithoutDying),
        208 => Ok(TriggerObservationCondition::Exploited),
        210 => Ok(TriggerObservationCondition::CausedByOpponent),
        253 => Ok(TriggerObservationCondition::CausedByOpponentToOwnZone),
        213 => Ok(TriggerObservationCondition::FirstAttackThisTurn),
        215 => Ok(TriggerObservationCondition::FirstForObjectThisTurn),
        209 => Ok(TriggerObservationCondition::CountersBy(
            super::decode_trigger_controller_scope(decoder.u8()?)?,
        )),
        241 => Ok(TriggerObservationCondition::NotDeclaredAsAttacker),
        207 => Ok(TriggerObservationCondition::OriginNotBattlefield),
        254 => Ok(TriggerObservationCondition::LifeLostExactly(decoder.u32()?)),
        205 => Ok(TriggerObservationCondition::CounterTotalReaches(
            decoder.u32()?,
        )),
        14 => Ok(TriggerObservationCondition::SourceHasKeyword(
            crate::KeywordAbilityId::from_index(decoder.u32()?),
        )),
        16 => Ok(TriggerObservationCondition::SpellManaValueParity {
            odd: decoder.bool()?,
        }),
        13 => Ok(TriggerObservationCondition::SourceSaddled),
        12 => Ok(TriggerObservationCondition::SpellCastOrdinal(
            decoder.u32()?,
        )),
        15 => {
            Ok(TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(decoder.i64()?))
        }
        tag => super::super::permanent_condition::decode_with_tag(
            decoder,
            includes_required_supertypes,
            tag,
        )
        .map(TriggerObservationCondition::PermanentSet),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn draw_ordinal_has_a_distinct_tag_and_unknown_tags_are_refused() {
        for (condition, expected) in [
            (
                TriggerObservationCondition::FriendlyTargetOrdinal(2),
                vec![1, 19, 2, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(6),
                vec![1, 20, 6, 0, 0, 0, 0, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::SpellCastOutsideHand,
                vec![1, 21],
            ),
            (TriggerObservationCondition::OnlyOnceEachTurn, vec![1, 22]),
            (TriggerObservationCondition::SpellCastFromHand, vec![1, 23]),
            (
                TriggerObservationCondition::SpellNameInCasterGraveyard,
                vec![1, 235],
            ),
            (TriggerObservationCondition::CardPlayed, vec![1, 199]),
            (
                TriggerObservationCondition::ToSourceControllersZone,
                vec![1, 194],
            ),
            (
                TriggerObservationCondition::DrawOrdinal(2),
                vec![1, 17, 2, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::SpellManaValueParity { odd: true },
                vec![1, 16, 1],
            ),
            (
                TriggerObservationCondition::SpellManaValueAtMost(3),
                vec![1, 195, 3, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::SpellManaValueAtLeast(5),
                vec![1, 198, 5, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::SpellCardProperty(
                    vizier_rules::CardProperty::ManaCostContainsX,
                ),
                vec![1, 196, 2, 0, 0, 0, 0, 0, 0, 0],
            ),
            (
                TriggerObservationCondition::SpellCardProperty(
                    vizier_rules::CardProperty::WasKicked,
                ),
                vec![1, 196, 3, 0, 0, 0, 0, 0, 0, 0],
            ),
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, Some(&condition)).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes, expected);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder, true).unwrap(), Some(condition));
            decoder.finish().unwrap();
        }
        for bytes in [
            &[1, 18][..],
            &[1, 255][..],
            &[1, 17, 2][..],
            &[1, 195, 3][..],
            &[1, 198, 5][..],
            &[1, 196, 255, 0, 0, 0, 0, 0, 0, 0][..],
        ] {
            assert!(decode(&mut Decoder::new(bytes).unwrap(), true).is_err());
        }
    }
}
