use super::{
    ArtifactError, Decoder, Encoder, decode_id, decode_ids, decode_mana_color, encode_id,
    encode_ids, mana_color_tag, unknown,
};
use crate::{StaticContribution, StaticControllerScope, StaticSelectorDefinition};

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
    let relation = value.selector.object_relation.tag();
    if let Some(counter) = value.selector.with_counter {
        encoder.u8(relation | 128);
        encoder.i64(counter.runtime_tag());
    } else {
        encoder.u8(relation);
    }
    encoder.option(
        value.condition.as_ref(),
        super::super::permanent_condition::encode,
    )?;
    Ok(())
}

pub(crate) fn decode_static_contribution(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
    includes_static_supertype: bool,
) -> Result<StaticContribution, ArtifactError> {
    let program = decode_id(decoder)?;
    let layer = decoder.option(Decoder::u16)?;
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
    let object_relation = match relation_tag & 127 {
        1 => crate::StaticObjectRelation::Any,
        2 => crate::StaticObjectRelation::Source,
        3 => crate::StaticObjectRelation::OtherThanSource,
        4 => crate::StaticObjectRelation::AttachedToSource,
        5 => crate::StaticObjectRelation::ChosenCreatureType,
        6 => crate::StaticObjectRelation::PairedWithSource,
        7 => {
            crate::StaticObjectRelation::SpellsCastBySourceController(crate::SpellGrantFilter::All)
        }
        8 => crate::StaticObjectRelation::SpellsCastBySourceController(
            crate::SpellGrantFilter::Noncreature,
        ),
        9 => crate::StaticObjectRelation::SpellsCastBySourceController(
            crate::SpellGrantFilter::InstantOrSorcery,
        ),
        10 => crate::StaticObjectRelation::EnchantedByAnyAura,
        11 => crate::StaticObjectRelation::Nontoken,
        12 => crate::StaticObjectRelation::OtherNontokenThanSource,
        13 => crate::StaticObjectRelation::CardsInSourceControllerGraveyard,
        tag => return Err(unknown("static_object_relation", tag)),
    };
    let with_counter = if relation_tag & 128 != 0 {
        Some(
            crate::CounterKind::from_runtime_tag(decoder.i64()?)
                .ok_or(ArtifactError::InvalidReference)?,
        )
    } else {
        None
    };
    Ok(StaticContribution {
        program,
        layer,
        selector: StaticSelectorDefinition {
            permanent_types,
            excluded_permanent_types,
            subtypes,
            supertype,
            color,
            color_negated,
            controller,
            tapped,
            source_tapped,
            with_counter,
            attacking,
            blocking,
            object_relation,
        },
        condition: decoder.option(|decoder| {
            super::super::permanent_condition::decode(decoder, includes_required_supertypes)
        })?,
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
                excluded_permanent_types: Vec::new(),
                subtypes: Vec::new(),
                supertype: None,
                color: None,
                color_negated: false,
                controller: StaticControllerScope::SourceController,
                tapped: None,
                source_tapped: None,
                with_counter: None,
                attacking: false,
                blocking: false,
                object_relation: relation,
            },
            condition: None,
        }
    }

    #[test]
    fn nontoken_relations_have_distinct_tags_and_refuse_unknown() {
        let encode = |relation| {
            let mut encoder = Encoder::default();
            encode_static_contribution(&mut encoder, &contribution(relation), true).unwrap();
            encoder.finish()
        };
        let legacy = encode(StaticObjectRelation::OtherThanSource);
        for relation in [
            StaticObjectRelation::Nontoken,
            StaticObjectRelation::OtherNontokenThanSource,
            StaticObjectRelation::CardsInSourceControllerGraveyard,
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
            let mut invalid = bytes;
            invalid[differences[0]] = 14;
            assert!(
                decode_static_contribution(&mut Decoder::new(&invalid).unwrap(), true, true)
                    .is_err()
            );
        }
    }
}
