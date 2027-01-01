#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    ArtifactError, Decoder, Encoder, decode_id, decode_ids, decode_mana_color, encode_id,
    encode_ids, mana_color_tag, unknown,
};
use crate::{
    StaticContribution, StaticContributionValue, StaticControllerScope, StaticSelectorDefinition,
};

pub(crate) fn encode_static_contribution(
    encoder: &mut Encoder,
    value: &StaticContribution,
    includes_static_supertype: bool,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encode_id(encoder, value.program);
    encoder.bool(value.layer.is_some());
    if let Some(layer) = value.layer {
        encoder.u16(layer);
    }
    encoder.u8(match value.selector.type_match {
        crate::StaticTypeMatch::Any => 0,
        crate::StaticTypeMatch::All => 1,
    });
    encode_ids(encoder, &value.selector.permanent_types)?;
    encode_ids(encoder, &value.selector.excluded_permanent_types)?;
    encode_ids(encoder, &value.selector.subtypes)?;
    if includes_static_supertype {
        encoder.option(value.selector.supertype.as_ref(), |encoder, supertype| {
            encode_id(encoder, *supertype);
            Ok(())
        })?;
    }
    encoder.option(value.selector.color.as_ref(), |encoder, color| {
        let tag = mana_color_tag(*color);
        encoder.u8(if value.selector.color_negated {
            tag + 6
        } else {
            tag
        });
        Ok(())
    })?;
    encoder.u8(match value.selector.controller {
        StaticControllerScope::Any => 1,
        StaticControllerScope::SourceController => 2,
        StaticControllerScope::EnchantedPlayer => 3,
        StaticControllerScope::OpponentOfSourceController => 4,
    });
    encoder.option(value.selector.tapped.as_ref(), |encoder, tapped| {
        encoder.bool(*tapped);
        Ok(())
    })?;
    encoder.option(value.selector.source_tapped.as_ref(), |encoder, tapped| {
        encoder.bool(*tapped);
        Ok(())
    })?;
    encoder.bool(value.selector.attacking);
    encoder.bool(value.selector.blocking);
    let relation = value.selector.object_relation.tag()
        | if value.value.is_some() {
            COUNTED_VALUE
        } else {
            0
        }
        | if value.selector.predicate.is_some() {
            SHARED_PREDICATE
        } else {
            0
        };
    if let Some(filter) = value.selector.object_filter {
        encoder.u8(relation | 128);
        encode_zone_domain(encoder, value.selector.object_relation);
        encoder.i64(filter.runtime_tag());
    } else {
        encoder.u8(relation);
        encode_zone_domain(encoder, value.selector.object_relation);
    }
    encoder.option(
        value.condition.as_ref(),
        super::super::permanent_condition::encode,
    )?;
    if let Some(counted) = value.value {
        encode_id(encoder, counted.program);
        encoder.u16(counted.register);
    }
    if let Some(predicate) = &value.selector.predicate {
        super::encode_selection_predicate(encoder, predicate)?;
    }
    Ok(())
}

/// The zones and subject of a zone domain, after its relation byte.
fn encode_zone_domain(encoder: &mut Encoder, relation: crate::StaticObjectRelation) {
    if let Some(domain) = relation.zone_domain() {
        encoder.u8(domain.zones.bits());
        encoder.u8(domain.subject.tag());
    }
    if let Some(colors) = relation.spell_grant_colors() {
        encoder.u8(colors);
    }
}

fn decode_zone_domain(decoder: &mut Decoder<'_>) -> Result<crate::StaticZoneDomain, ArtifactError> {
    let zones = decoder.u8()?;
    let zones =
        crate::StaticZones::from_bits(zones).ok_or_else(|| unknown("static_zones", zones))?;
    let subject = decoder.u8()?;
    let subject = crate::StaticZoneSubject::from_tag(subject)
        .ok_or_else(|| unknown("static_zone_subject", subject))?;
    Ok(crate::StaticZoneDomain { zones, subject })
}

/// The bit of the relation byte that states a counted value follows the
/// condition. A contribution without one keeps its earlier bytes.
const COUNTED_VALUE: u8 = 64;

/// The bit of the relation byte that states a shared object predicate follows
/// the other fields. A contribution without one keeps its earlier bytes.
const SHARED_PREDICATE: u8 = 32;

pub(crate) fn decode_static_contribution(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
    includes_static_supertype: bool,
) -> Result<StaticContribution, ArtifactError> {
    let program = decode_id(decoder)?;
    let layer = decoder.option(Decoder::u16)?;
    let type_match = match decoder.u8()? {
        0 => crate::StaticTypeMatch::Any,
        1 => crate::StaticTypeMatch::All,
        tag => return Err(unknown("static_type_match", tag)),
    };
    let permanent_types = decode_ids(decoder)?;
    let excluded_permanent_types = decode_ids(decoder)?;
    let subtypes = decode_ids(decoder)?;
    let supertype = if includes_static_supertype {
        decoder.option(decode_id)?
    } else {
        None
    };
    let (color, color_negated) = decoder
        .option(|decoder| {
            let tag = decoder.u8()?;
            let (color_tag, negated) = if tag > 6 {
                (tag - 6, true)
            } else {
                (tag, false)
            };
            Ok((decode_mana_color(color_tag)?, negated))
        })?
        .map_or((None, false), |(color, negated)| (Some(color), negated));
    let controller = match decoder.u8()? {
        1 => StaticControllerScope::Any,
        2 => StaticControllerScope::SourceController,
        3 => StaticControllerScope::EnchantedPlayer,
        4 => StaticControllerScope::OpponentOfSourceController,
        tag => return Err(unknown("static_controller_scope", tag)),
    };
    let tapped = decoder.option(Decoder::bool)?;
    let source_tapped = decoder.option(Decoder::bool)?;

    let attacking = decoder.bool()?;
    let blocking = if includes_required_supertypes {
        decoder.bool()?
    } else {
        false
    };
    let relation_tag = decoder.u8()?;
    let object_relation = match relation_tag & (SHARED_PREDICATE - 1) {
        1 => crate::StaticObjectRelation::Any,
        2 => crate::StaticObjectRelation::Source,
        3 => crate::StaticObjectRelation::OtherThanSource,
        4 => crate::StaticObjectRelation::AttachedToSource,
        5 => crate::StaticObjectRelation::ChosenCreatureType,
        6 => crate::StaticObjectRelation::PairedWithSource,
        21 => crate::StaticObjectRelation::ChosenObject,
        7 => {
            crate::StaticObjectRelation::SpellsCastBySourceController(crate::SpellGrantFilter::All)
        }
        8 => crate::StaticObjectRelation::SpellsCastBySourceController(
            crate::SpellGrantFilter::Noncreature,
        ),
        9 => crate::StaticObjectRelation::SpellsCastBySourceController(
            crate::SpellGrantFilter::InstantOrSorcery,
        ),
        19 => {
            let mask = decoder.u8()?;
            if mask == 0 || (mask & !0b1_1111) != 0 {
                return Err(unknown("spell_grant_colors", mask));
            }
            crate::StaticObjectRelation::SpellsCastBySourceController(
                crate::SpellGrantFilter::InstantOrSorceryOfColors(mask),
            )
        }
        20 => crate::StaticObjectRelation::SpellsCastBySourceController(
            crate::SpellGrantFilter::NoncreatureFromExile,
        ),
        10 => crate::StaticObjectRelation::EnchantedByAnyAura,
        16 => crate::StaticObjectRelation::EquippedByAnyEquipment,
        14 => crate::StaticObjectRelation::Token,
        15 => crate::StaticObjectRelation::OtherTokenThanSource,
        11 => crate::StaticObjectRelation::Nontoken,
        12 => crate::StaticObjectRelation::OtherNontokenThanSource,
        13 => crate::StaticObjectRelation::CardsInSourceControllerGraveyard,
        17 => crate::StaticObjectRelation::ChosenColor,
        18 => crate::StaticObjectRelation::InZones(decode_zone_domain(decoder)?),
        tag => return Err(unknown("static_object_relation", tag)),
    };
    let object_filter = if relation_tag & 128 != 0 {
        Some(
            crate::StaticObjectFilter::from_runtime_tag(decoder.i64()?)
                .ok_or(ArtifactError::InvalidReference)?,
        )
    } else {
        None
    };
    let condition = decoder.option(|decoder| {
        super::super::permanent_condition::decode(decoder, includes_required_supertypes)
    })?;
    let value = if relation_tag & COUNTED_VALUE != 0 {
        Some(StaticContributionValue {
            program: decode_id(decoder)?,
            register: decoder.u16()?,
        })
    } else {
        None
    };
    let predicate = if relation_tag & SHARED_PREDICATE != 0 {
        Some(Box::new(super::decode_selection_predicate(decoder)?))
    } else {
        None
    };
    Ok(StaticContribution {
        program,
        layer,
        selector: StaticSelectorDefinition {
            permanent_types,
            type_match,
            excluded_permanent_types,
            subtypes,
            supertype,
            color,
            color_negated,
            controller,
            tapped,
            source_tapped,
            object_filter,
            attacking,
            blocking,
            object_relation,
            predicate,
        },
        condition,
        value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProgramId, StaticObjectRelation};

    fn contribution(relation: StaticObjectRelation) -> StaticContribution {
        StaticContribution {
            program: ProgramId::from_index(0),
            layer: None,
            selector: StaticSelectorDefinition {
                permanent_types: Vec::new(),
                type_match: crate::StaticTypeMatch::Any,
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
                supertype: None,
                color: None,
                color_negated: false,
                controller: StaticControllerScope::SourceController,
                tapped: None,
                source_tapped: None,
                object_filter: None,
                attacking: false,
                blocking: false,
                object_relation: relation,
                predicate: None,
            },
            condition: None,
            value: None,
        }
    }

    #[test]
    fn enchanted_player_negated_supertype_roundtrips_and_unknown_controller_is_refused() {
        use crate::{SelectionPredicateDefinition, Supertype};
        use vizier_rules::ObjectPredicate;

        let mut value = contribution(StaticObjectRelation::Any);
        value.selector.controller = StaticControllerScope::EnchantedPlayer;
        value.selector.permanent_types = vec![crate::CardTypeId::from_index(0)];
        value.selector.predicate = Some(Box::new(SelectionPredicateDefinition {
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::Supertype(
                Supertype::Legendary.runtime_tag(),
            ))),
            inputs: vec![],
        }));
        let encode = |value: &StaticContribution| {
            let mut encoder = Encoder::default();
            encode_static_contribution(&mut encoder, value, true).unwrap();
            encoder.finish()
        };
        let bytes = encode(&value);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            decode_static_contribution(&mut decoder, true, true).unwrap(),
            value
        );
        decoder.finish().unwrap();

        let mut any = value.clone();
        any.selector.controller = StaticControllerScope::Any;
        let other_bytes = encode(&any);
        let differences = bytes
            .iter()
            .zip(&other_bytes)
            .enumerate()
            .filter_map(|(index, (left, right))| (left != right).then_some(index))
            .collect::<Vec<_>>();
        assert_eq!(differences.len(), 1);
        for tag in [0, 5, u8::MAX] {
            let mut invalid = bytes.clone();
            invalid[differences[0]] = tag;
            assert!(
                decode_static_contribution(&mut Decoder::new(&invalid).unwrap(), true, true)
                    .is_err()
            );
        }

        let mut positive = value.clone();
        positive.selector.predicate.as_mut().unwrap().predicate =
            ObjectPredicate::Supertype(Supertype::Legendary.runtime_tag());
        let positive_bytes = encode(&positive);
        assert_ne!(bytes, positive_bytes);
        let mut decoder = Decoder::new(&positive_bytes).unwrap();
        assert_eq!(
            decode_static_contribution(&mut decoder, true, true).unwrap(),
            positive
        );
        decoder.finish().unwrap();
    }

    #[test]
    fn static_filters_preserve_named_counter_tags_and_reject_unknown_values() {
        use crate::{CounterKind, StaticObjectFilter};
        let original = CounterKind::PlusOnePlusOne;
        assert_eq!(
            StaticObjectFilter::Counter(original).runtime_tag(),
            original.runtime_tag()
        );
        for filter in [
            StaticObjectFilter::Counter(original),
            StaticObjectFilter::AnyCounter,
            StaticObjectFilter::HasKeyword(crate::GrantedKeyword::Flying),
            StaticObjectFilter::HasKeyword(crate::GrantedKeyword::Defender),
            StaticObjectFilter::HasToxic,
            StaticObjectFilter::AttackingLastChosenPlayer,
            StaticObjectFilter::Modified,
            StaticObjectFilter::State(vizier_rules::ObjectStateFact::Commander),
            StaticObjectFilter::State(vizier_rules::ObjectStateFact::FaceDown),
            StaticObjectFilter::State(vizier_rules::ObjectStateFact::Goaded),
        ] {
            let mut value = contribution(StaticObjectRelation::OtherThanSource);
            value.selector.object_filter = Some(filter);
            let mut encoder = Encoder::default();
            encode_static_contribution(&mut encoder, &value, true).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(
                decode_static_contribution(&mut decoder, true, true).unwrap(),
                value
            );
            decoder.finish().unwrap();
        }
        for unknown in [-899, -901, -999_999, i64::MIN, i64::MAX] {
            assert_eq!(StaticObjectFilter::from_runtime_tag(unknown), None);
        }
    }

    #[test]
    fn static_type_match_roundtrips_and_rejects_unknown_tags() {
        let mut value = contribution(StaticObjectRelation::OtherThanSource);
        let first = crate::CardTypeId::from_index(0);
        let second = crate::CardTypeId::from_index(1);
        value.selector.permanent_types = vec![first, second];
        let encode = |value: &StaticContribution| {
            let mut encoder = Encoder::default();
            encode_static_contribution(&mut encoder, value, true).unwrap();
            encoder.finish()
        };
        let any = encode(&value);
        assert!(value.selector.matches_permanent_types(&[first]));
        value.selector.type_match = crate::StaticTypeMatch::All;
        let both = encode(&value);
        let mut decoder = Decoder::new(&both).unwrap();
        assert_eq!(
            decode_static_contribution(&mut decoder, true, true).unwrap(),
            value
        );
        decoder.finish().unwrap();
        let mode = any.iter().zip(&both).position(|(a, b)| a != b).unwrap();
        let mut invalid = both;
        invalid[mode] = 2;
        assert!(
            decode_static_contribution(&mut Decoder::new(&invalid).unwrap(), true, true).is_err()
        );

        let selector = &mut value.selector;
        assert!(selector.valid_type_match());
        assert!(!selector.matches_permanent_types(&[first]));
        assert!(!selector.matches_permanent_types(&[second]));
        assert!(selector.matches_permanent_types(&[second, first]));
        for invalid in [vec![], vec![first], vec![first, first], vec![second, first]] {
            selector.permanent_types = invalid;
            assert!(!selector.valid_type_match());
        }
    }

    #[test]
    fn static_relations_have_distinct_tags_and_refuse_unknown() {
        let encode = |relation| {
            let mut encoder = Encoder::default();
            encode_static_contribution(&mut encoder, &contribution(relation), true).unwrap();
            encoder.finish()
        };
        let legacy = encode(StaticObjectRelation::OtherThanSource);
        for relation in [
            StaticObjectRelation::Token,
            StaticObjectRelation::OtherTokenThanSource,
            StaticObjectRelation::Nontoken,
            StaticObjectRelation::OtherNontokenThanSource,
            StaticObjectRelation::CardsInSourceControllerGraveyard,
            StaticObjectRelation::EnchantedByAnyAura,
            StaticObjectRelation::EquippedByAnyEquipment,
            StaticObjectRelation::ChosenColor,
        ] {
            let bytes = encode(relation);
            let differences = legacy
                .iter()
                .zip(&bytes)
                .enumerate()
                .filter_map(|(index, (a, b))| (a != b).then_some(index))
                .collect::<Vec<_>>();
            assert_eq!(differences.len(), 1);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(
                decode_static_contribution(&mut decoder, true, true).unwrap(),
                contribution(relation)
            );
            decoder.finish().unwrap();
            for unknown in [0, 18, 127, 145, u8::MAX] {
                let mut invalid = bytes.clone();
                invalid[differences[0]] = unknown;
                assert!(
                    decode_static_contribution(&mut Decoder::new(&invalid).unwrap(), true, true)
                        .is_err()
                );
            }
        }
    }
}
