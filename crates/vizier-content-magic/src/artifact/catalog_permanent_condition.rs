use crate::{
    BasicLandType, DefinitionCatalog, ManaColor, PermanentSetColor, PermanentSetCondition,
    PermanentSetController, PermanentSetPredicate, PermanentSetQuantifier,
    SourceControllerTurnScope, StaticContribution, TriggerDefinition,
};

use super::{
    ArtifactError, Decoder, Encoder, decode_ids, encode_ids, unknown, validate_canonical_ids,
};

#[path = "catalog_permanent_condition_color.rs"]
mod color_codec;

#[cfg(test)]
#[path = "catalog_ascend_condition_tests.rs"]
mod ascend_tests;
#[cfg(test)]
#[path = "catalog_attached_aura_condition_tests.rs"]
mod attached_aura_tests;
#[cfg(test)]
#[path = "catalog_permanent_condition_attached_controller_tests.rs"]
mod attached_controller_tests;
#[cfg(test)]
#[path = "catalog_delirium_condition_tests.rs"]
mod delirium_tests;
#[cfg(test)]
#[path = "catalog_descend_condition_tests.rs"]
mod descend_tests;
#[cfg(test)]
#[path = "catalog_fateful_hour_condition_tests.rs"]
mod fateful_hour_tests;
#[cfg(test)]
#[path = "catalog_hellbent_condition_tests.rs"]
mod hellbent_tests;
#[cfg(test)]
#[path = "catalog_max_speed_condition_tests.rs"]
mod max_speed_tests;
#[cfg(test)]
#[path = "catalog_metalcraft_condition_tests.rs"]
mod metalcraft_tests;
#[cfg(test)]
#[path = "catalog_station_condition_tests.rs"]
mod station_tests;
#[cfg(test)]
#[path = "catalog_storied_condition_tests.rs"]
mod storied_tests;
#[cfg(test)]
#[path = "catalog_permanent_condition_tests.rs"]
mod tests;

pub(super) fn encode(
    encoder: &mut Encoder,
    condition: &PermanentSetCondition,
) -> Result<(), ArtifactError> {
    let predicate = &condition.predicate;
    // Negation and the turn scope share the leading tag. Tags 0 and 1 are the
    // original booleans, so packs compiled before the scope existed decode
    // unchanged. The catalog codec marker determines whether the supertype
    // list follows the card-type list.
    let scope_tag = match (condition.negated, predicate.source_controller_turn) {
        (false, None) => 0,
        (true, None) => 1,
        (false, Some(SourceControllerTurnScope::ActivePlayer)) => 2,
        (false, Some(SourceControllerTurnScope::NonActivePlayer)) => 3,
        (true, Some(SourceControllerTurnScope::ActivePlayer)) => 4,
        (true, Some(SourceControllerTurnScope::NonActivePlayer)) => 5,
    };
    encoder.u8(scope_tag + u8::from(predicate.attached_basic_land_type.is_some()) * 6);
    encode_ids(encoder, &predicate.card_types)?;
    encode_ids(encoder, &predicate.required_supertypes)?;
    encode_ids(encoder, &predicate.required_subtypes)?;
    encode_ids(encoder, &predicate.excluded_subtypes)?;
    encoder.option(predicate.controller.as_ref(), |encoder, value| {
        match value {
            PermanentSetController::SourceController => encoder.u8(1),
            PermanentSetController::SourceChosenPlayer { slot } => {
                encoder.u8(2);
                encoder.u16(*slot);
            }
            PermanentSetController::OpponentOfSourceController => encoder.u8(3),
            PermanentSetController::AttachedObjectController => encoder.u8(4),
        }
        Ok(())
    })?;
    match condition.quantifier {
        PermanentSetQuantifier::SourceControllerControlsOwnCommander => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(15);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerGainedLifeThisTurn => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(16);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerCelebration => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(17);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerLifeAtMost(threshold) => {
            encoder.option(Some(&threshold), |encoder, threshold| {
                encoder.u8(18);
                encoder.i64(*threshold);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerHandEmpty => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(13);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerHandSizeAtLeast(minimum) => {
            encoder.option(Some(&minimum), |encoder, minimum| {
                encoder.u8(25);
                encoder.u32(*minimum);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(qualifier, minimum) => {
            encoder.option(Some(&minimum), |encoder, minimum| {
                encoder.u8(28);
                encoder.u8(qualifier.map_or(0, crate::SpellCastQualifier::tag));
                encoder.u32(*minimum);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(minimum) => {
            encoder.option(Some(&minimum), |encoder, minimum| {
                encoder.u8(27);
                encoder.u32(*minimum);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceEquipped => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(26);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerMaxSpeed => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(10);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::OpponentCountersAtLeast(condition) => {
            encoder.option(Some(&condition), |encoder, condition| {
                encoder.u8(12);
                encoder.u8(super::counter_kind_tag(condition.counter));
                encoder.u32(condition.count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerHasEnduringStory => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(19);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerHasCitysBlessing => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(11);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceCounterCountExact { counter, count } => {
            encoder.option(Some(&counter), |encoder, counter| {
                encoder.u8(5);
                encoder.u8(super::counter_kind_tag(*counter));
                encoder.u32(count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceCounterCountAtLeast { counter, count } => {
            encoder.option(Some(&counter), |encoder, counter| {
                encoder.u8(6);
                encoder.u8(super::counter_kind_tag(*counter));
                encoder.u32(count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(count) => {
            encoder.option(Some(&count), |encoder, count| {
                encoder.u8(7);
                encoder.u32(*count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count) => {
            encoder.option(Some(&count), |encoder, count| {
                encoder.u8(14);
                encoder.u32(*count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(count) => {
            encoder.option(Some(&count), |encoder, count| {
                encoder.u8(8);
                encoder.u32(*count);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::AttachedObjectHasCardType(card_type) => {
            encoder.option(Some(&card_type), |encoder, card_type| {
                encoder.u8(20);
                encoder.u32(card_type.index());
                Ok(())
            })?;
        }
        PermanentSetQuantifier::AttachedObjectHasOtherAura => {
            encoder.option(Some(&()), |encoder, ()| {
                encoder.u8(22);
                Ok(())
            })?;
        }
        PermanentSetQuantifier::AttachedObjectHasColor(color) => {
            encoder.option(Some(&color), |encoder, color| {
                encoder.u8(23);
                encoder.u8(super::values::mana_color_tag(*color));
                Ok(())
            })?;
        }
        PermanentSetQuantifier::Program(program) => {
            encoder.option(Some(&program), |encoder, program| {
                encoder.u8(29);
                encoder.u32(program.index());
                Ok(())
            })?;
        }
        PermanentSetQuantifier::AttachedObjectControllerControlsAnother(kind) => {
            encoder.option(Some(&kind), |encoder, kind| {
                encoder.u8(24);
                encoder.u32(kind.index());
                Ok(())
            })?;
        }
        PermanentSetQuantifier::CountAtLeast(count) => {
            encoder.u8(1);
            encoder.u8(9);
            encoder.u32(count);
            encoder.option(predicate.color.as_ref(), |encoder, color| {
                color_codec::encode_counted(encoder, *color)
            })?;
        }
        quantifier => {
            encoder.option(predicate.color.as_ref(), |encoder, color| {
                color_codec::encode_for_quantifier(encoder, *color, quantifier)
            })?;
        }
    }

    encoder.bool(predicate.nontoken);
    encoder.option(
        predicate.original_expansion.as_ref(),
        |encoder, expansion| {
            encoder.u64(expansion.raw());
            Ok(())
        },
    )?;
    encoder.bool(predicate.exclude_source);
    if let Some(land_type) = predicate.attached_basic_land_type {
        encoder.u8(land_type.runtime_bit());
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
) -> Result<PermanentSetCondition, ArtifactError> {
    let tag = decoder.u8()?;
    decode_with_tag(decoder, includes_required_supertypes, tag)
}

pub(super) fn decode_with_tag(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
    tag: u8,
) -> Result<PermanentSetCondition, ArtifactError> {
    let (negated, source_controller_turn, has_attached_basic_land_type) = decode_scope(tag)?;
    let card_types = decode_ids(decoder)?;
    let required_supertypes = if includes_required_supertypes {
        decode_ids(decoder)?
    } else {
        Vec::new()
    };
    let required_subtypes = decode_ids(decoder)?;
    let excluded_subtypes = decode_ids(decoder)?;
    let controller = decoder.option(|decoder| match decoder.u8()? {
        1 => Ok(PermanentSetController::SourceController),
        2 => Ok(PermanentSetController::SourceChosenPlayer {
            slot: decoder.u16()?,
        }),
        3 => Ok(PermanentSetController::OpponentOfSourceController),
        4 => Ok(PermanentSetController::AttachedObjectController),
        tag => Err(unknown("permanent-set controller", tag)),
    })?;
    let mut counted_color = None;
    let color = decoder.option(|decoder| match decoder.u8()? {
        1 => Ok((
            PermanentSetColor::Constant(super::values::decode_mana_color(decoder.u8()?)?),
            PermanentSetQuantifier::AnyPermanent,
        )),
        2 => Ok((
            PermanentSetColor::SourceChosenColor {
                slot: decoder.u16()?,
            },
            PermanentSetQuantifier::AnyPermanent,
        )),
        3 => Ok((
            PermanentSetColor::Constant(super::values::decode_mana_color(decoder.u8()?)?),
            PermanentSetQuantifier::UniqueMostCommonColor,
        )),
        4 => Ok((
            PermanentSetColor::SourceChosenColor {
                slot: decoder.u16()?,
            },
            PermanentSetQuantifier::UniqueMostCommonColor,
        )),
        21 => Ok((
            color_codec::decode_any_of_two(decoder)?,
            PermanentSetQuantifier::AnyPermanent,
        )),
        5 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceCounterCountExact {
                counter: super::decode_counter_kind(decoder.u8()?)?,
                count: decoder.u32()?,
            },
        )),
        6 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceCounterCountAtLeast {
                counter: super::decode_counter_kind(decoder.u8()?)?,
                count: decoder.u32()?,
            },
        )),
        12 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::OpponentCountersAtLeast(crate::OpponentCounterThreshold {
                counter: super::decode_counter_kind(decoder.u8()?)?,
                count: decoder.u32()?,
            }),
        )),
        7 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(decoder.u32()?),
        )),
        14 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(
                decoder.u32()?,
            ),
        )),
        8 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(decoder.u32()?),
        )),
        9 => {
            let count = decoder.u32()?;
            counted_color = decoder.option(|decoder| match decoder.u8()? {
                1 => Ok(PermanentSetColor::Constant(
                    super::values::decode_mana_color(decoder.u8()?)?,
                )),
                2 => Ok(PermanentSetColor::SourceChosenColor {
                    slot: decoder.u16()?,
                }),
                3 => color_codec::decode_any_of_two(decoder),
                tag => Err(unknown("counted permanent-set color", tag)),
            })?;
            Ok((
                PermanentSetColor::Constant(ManaColor::Colorless),
                PermanentSetQuantifier::CountAtLeast(count),
            ))
        }
        10 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerMaxSpeed,
        )),
        11 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerHasCitysBlessing,
        )),
        19 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerHasEnduringStory,
        )),
        15 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerControlsOwnCommander,
        )),
        16 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerGainedLifeThisTurn,
        )),
        17 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerCelebration,
        )),
        18 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerLifeAtMost(decoder.i64()?),
        )),
        20 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::AttachedObjectHasCardType(crate::CardTypeId::from_index(
                decoder.u32()?,
            )),
        )),
        22 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::AttachedObjectHasOtherAura,
        )),
        13 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerHandEmpty,
        )),
        25 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerHandSizeAtLeast(decoder.u32()?),
        )),
        28 => {
            let qualifier = match decoder.u8()? {
                0 => None,
                tag => Some(
                    crate::SpellCastQualifier::from_tag(tag)
                        .ok_or_else(|| unknown("spell cast qualifier", tag))?,
                ),
            };
            Ok((
                PermanentSetColor::Constant(ManaColor::Colorless),
                PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(
                    qualifier,
                    decoder.u32()?,
                ),
            ))
        }
        27 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(decoder.u32()?),
        )),
        26 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::SourceEquipped,
        )),
        23 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::AttachedObjectHasColor(super::values::decode_mana_color(
                decoder.u8()?,
            )?),
        )),
        24 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::AttachedObjectControllerControlsAnother(
                crate::CardTypeId::from_index(decoder.u32()?),
            ),
        )),
        29 => Ok((
            PermanentSetColor::Constant(ManaColor::Colorless),
            PermanentSetQuantifier::Program(crate::ProgramId::from_index(decoder.u32()?)),
        )),
        tag => Err(unknown("permanent-set color", tag)),
    })?;

    let nontoken = decoder.bool()?;
    let original_expansion = decoder.option(|decoder| {
        crate::ExpansionCode::from_raw(decoder.u64()?).map_err(|_| ArtifactError::InvalidReference)
    })?;
    let exclude_source = decoder.bool()?;
    let attached_basic_land_type = has_attached_basic_land_type
        .then(|| {
            let bit = decoder.u8()?;
            let land_type = BasicLandType::ALL
                .into_iter()
                .find(|land_type| land_type.runtime_bit() == bit)
                .ok_or(ArtifactError::InvalidReference)?;
            Ok::<BasicLandType, ArtifactError>(land_type)
        })
        .transpose()?;
    let condition = PermanentSetCondition {
        negated,
        quantifier: color.map(|(_, quantifier)| quantifier).unwrap_or_default(),
        predicate: PermanentSetPredicate {
            card_types,
            required_supertypes,
            required_subtypes,
            excluded_subtypes,
            controller,
            color: counted_color.or_else(|| {
                color.and_then(|(color, quantifier)| {
                    matches!(
                        quantifier,
                        PermanentSetQuantifier::AnyPermanent
                            | PermanentSetQuantifier::UniqueMostCommonColor
                    )
                    .then_some(color)
                })
            }),
            nontoken,
            original_expansion,
            exclude_source,
            attached_basic_land_type,
            source_controller_turn,
        },
    };
    validate_condition_values(&condition)?;
    Ok(condition)
}

fn validate_condition_values(condition: &PermanentSetCondition) -> Result<(), ArtifactError> {
    if let PermanentSetQuantifier::OpponentCountersAtLeast(threshold) = condition.quantifier
        && (threshold.count == 0 || condition.predicate != PermanentSetPredicate::default())
    {
        return Err(ArtifactError::InvalidReference);
    }
    if matches!(
        condition.quantifier,
        PermanentSetQuantifier::SourceControllerHasCitysBlessing
            | PermanentSetQuantifier::SourceControllerHasEnduringStory
            | PermanentSetQuantifier::SourceControllerControlsOwnCommander
            | PermanentSetQuantifier::SourceControllerCelebration
            | PermanentSetQuantifier::SourceControllerHandEmpty
            | PermanentSetQuantifier::SourceControllerHandSizeAtLeast(_)
            | PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(_)
            | PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(_, _)
            | PermanentSetQuantifier::SourceEquipped
            | PermanentSetQuantifier::SourceControllerLifeAtMost(_)
            | PermanentSetQuantifier::SourceControllerGainedLifeThisTurn
            | PermanentSetQuantifier::Program(_)
    ) && condition.predicate != PermanentSetPredicate::default()
    {
        return Err(ArtifactError::InvalidReference);
    }
    if matches!(
        condition.quantifier,
        PermanentSetQuantifier::SourceControllerHandSizeAtLeast(0)
            | PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(0)
            | PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(_, 0)
    ) {
        return Err(ArtifactError::InvalidReference);
    }
    if condition.quantifier == PermanentSetQuantifier::UniqueMostCommonColor
        && !matches!(
            condition.predicate.color,
            Some(PermanentSetColor::Constant(_) | PermanentSetColor::SourceChosenColor { .. })
        )
    {
        return Err(ArtifactError::InvalidReference);
    }
    if matches!(
        condition.quantifier,
        PermanentSetQuantifier::AttachedObjectHasCardType(_)
            | PermanentSetQuantifier::AttachedObjectHasColor(_)
            | PermanentSetQuantifier::AttachedObjectControllerControlsAnother(_)
    ) && condition.predicate != PermanentSetPredicate::default()
    {
        return Err(ArtifactError::InvalidReference);
    }
    if matches!(
        condition.quantifier,
        PermanentSetQuantifier::SourceControllerMaxSpeed
            | PermanentSetQuantifier::SourceCounterCountExact { .. }
    ) && (condition.negated || condition.predicate.constrains_permanents())
    {
        return Err(ArtifactError::InvalidReference);
    }
    // The opposite of a minimum is "N or fewer counters" (CR 603.8). A minimum
    // of zero always holds.
    if let PermanentSetQuantifier::SourceCounterCountAtLeast { count, .. } = condition.quantifier
        && (count == 0 || condition.predicate.constrains_permanents())
    {
        return Err(ArtifactError::InvalidReference);
    }
    // A graveyard threshold may be inverted, but it cannot also select
    // permanents. Zero is never emitted for a positive threshold.
    if let PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(count) =
        condition.quantifier
        && (count == 0 || !condition.predicate.valid_graveyard_filter())
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count)
    | PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(count) =
        condition.quantifier
        && (count == 0 || condition.predicate != PermanentSetPredicate::default())
    {
        return Err(ArtifactError::InvalidReference);
    }
    if condition.quantifier == PermanentSetQuantifier::AttachedObjectHasOtherAura
        && (condition.negated || condition.predicate != PermanentSetPredicate::default())
    {
        return Err(ArtifactError::InvalidReference);
    }
    if condition.predicate.attached_basic_land_type.is_some()
        && (condition.quantifier != PermanentSetQuantifier::AnyPermanent
            || condition.negated
            || !condition.predicate.card_types.is_empty()
            || !condition.predicate.required_supertypes.is_empty()
            || !condition.predicate.required_subtypes.is_empty()
            || !condition.predicate.excluded_subtypes.is_empty()
            || condition.predicate.controller.is_some()
            || condition.predicate.color.is_some()
            || condition.predicate.nontoken
            || condition.predicate.original_expansion.is_some()
            || condition.predicate.exclude_source
            || condition.predicate.source_controller_turn.is_some())
    {
        return Err(ArtifactError::InvalidReference);
    }
    validate_values(&condition.predicate)
}

fn validate_values(predicate: &PermanentSetPredicate) -> Result<(), ArtifactError> {
    if matches!(predicate.controller, Some(PermanentSetController::SourceChosenPlayer { slot }) if slot >= 16)
        || matches!(predicate.color, Some(PermanentSetColor::SourceChosenColor { slot }) if slot >= 16)
        || predicate.color == Some(PermanentSetColor::Constant(ManaColor::Colorless))
        || matches!(predicate.color, Some(PermanentSetColor::AnyOfTwo(first, second)) if first == second || first == ManaColor::Colorless || second == ManaColor::Colorless)
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

fn validate(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    condition: &PermanentSetCondition,
) -> Result<(), ArtifactError> {
    let predicate = &condition.predicate;
    validate_condition_values(condition)?;
    if let PermanentSetQuantifier::Program(program) = condition.quantifier
        && (ability.programs.condition != Some(program)
            || ability.kind != crate::AbilityKind::Static
            || !catalog.program(program).is_some_and(|definition| {
                crate::guards_static_ability(definition)
                    || crate::guards_declared_rule(definition)
                        && guards_declared_rules_only(catalog, ability, program)
            }))
    {
        return Err(ArtifactError::InvalidReference);
    }
    validate_choice_bindings(catalog, ability.owner, predicate)?;
    validate_canonical_ids(
        &predicate.card_types,
        catalog.registries.card_types.entries().len(),
        false,
    )?;
    if let PermanentSetQuantifier::AttachedObjectHasCardType(card_type)
    | PermanentSetQuantifier::AttachedObjectControllerControlsAnother(card_type) =
        condition.quantifier
        && catalog.registries.card_types.get(card_type).is_none()
    {
        return Err(ArtifactError::InvalidReference);
    }
    validate_canonical_ids(
        &predicate.required_supertypes,
        catalog.registries.supertypes.entries().len(),
        false,
    )?;
    validate_canonical_ids(
        &predicate.required_subtypes,
        catalog.registries.subtypes.entries().len(),
        false,
    )?;
    validate_canonical_ids(
        &predicate.excluded_subtypes,
        catalog.registries.subtypes.entries().len(),
        false,
    )
}

#[path = "catalog_combat_condition.rs"]
mod combat;
#[path = "catalog_layer_condition.rs"]
mod layer_guard;
#[path = "catalog_turn_type_condition.rs"]
pub(crate) mod turn_type;

/// Whether every contribution that `program` guards states a rule that the
/// engine asks only at a declaration.
fn guards_declared_rules_only(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    program: crate::ProgramId,
) -> bool {
    let mut guarded = ability
        .static_contributions
        .iter()
        .filter(|contribution| {
            contribution.condition.as_ref().is_some_and(|condition| {
                condition.quantifier == PermanentSetQuantifier::Program(program)
            })
        })
        .peekable();
    guarded.peek().is_some()
        && guarded.all(|contribution| {
            catalog
                .program(contribution.program)
                .and_then(|definition| crate::decode_static_operations(definition).ok())
                .is_some_and(|operations| operations.iter().all(crate::asked_only_at_declaration))
        })
}

pub(super) fn validate_static(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    contribution: &StaticContribution,
) -> Result<(), ArtifactError> {
    let Some(condition) = &contribution.condition else {
        return Ok(());
    };
    validate(catalog, ability, condition)?;
    // Only a state trigger states "N or fewer counters".
    if condition.negated
        && matches!(
            condition.quantifier,
            PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
        )
    {
        return Err(ArtifactError::InvalidReference);
    }
    let operations = catalog
        .program(contribution.program)
        .and_then(|program| crate::decode_static_operations(program).ok());
    if ability.kind != crate::AbilityKind::Static
        || operations.is_none_or(|operations| {
            operations.is_empty()
                || operations.iter().any(|operation| {
                    (!matches!(
                        operation,
                        crate::StaticOperation::ModifyPowerToughness { .. }
                            | crate::StaticOperation::DefinePowerToughness { .. }
                            | crate::StaticOperation::GrantAbility { .. }
                            | crate::StaticOperation::GrantSelectedKeyword(_)
                            | crate::StaticOperation::AnimateBasicLand { .. }
                            | crate::StaticOperation::ModifyPowerToughnessByValue { .. }
                    ) && !turn_type::permits(condition, contribution, operation)
                        && !layer_guard::permits(catalog, condition, operation)
                        // Layer 7b reads the guard where it sets the base
                        // (rules 611.3a and 613.4b). A guard program reads
                        // only layers 1 to 5, so it can name any object.
                        && !(matches!(
                            operation,
                            crate::StaticOperation::SetConstantBasePowerToughness { .. }
                        ) && (contribution.selector.object_relation
                            == crate::StaticObjectRelation::Source
                            || matches!(condition.quantifier, PermanentSetQuantifier::Program(_))))
                        && !permits_attached_type_condition(condition, contribution, operation)
                        && !combat::permits(
                            condition,
                            contribution,
                            operation,
                            catalog.registries.card_types.id_for("Creature"),
                        ))
                        || matches!(operation, crate::StaticOperation::AnimateBasicLand { .. })
                            && !matches!(
                                condition.quantifier,
                                PermanentSetQuantifier::SourceCounterCountExact { .. }
                                    | PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
                            )
                })
        })
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

// The attached object's types and colors are established in layers 4 and 5,
// before ability removal and constant base power and toughness (CR 613.1d,
// 613.1e, 613.4b).
fn permits_attached_type_condition(
    condition: &PermanentSetCondition,
    contribution: &StaticContribution,
    operation: &crate::StaticOperation,
) -> bool {
    matches!(
        (operation, &condition.quantifier),
        (
            crate::StaticOperation::RemoveSelectedKeyword(_)
                | crate::StaticOperation::SetConstantBasePowerToughness { .. },
            PermanentSetQuantifier::AttachedObjectHasCardType(_)
        ) | (
            crate::StaticOperation::RemoveAllAbilities { .. },
            PermanentSetQuantifier::AttachedObjectHasColor(_)
        )
    ) && !condition.negated
        && contribution.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
}

/// A zone change that excludes one zone leaves that side of the change open.
fn excluded_zone_change(
    condition: &crate::TriggerObservationCondition,
    trigger: &TriggerDefinition,
) -> bool {
    let (from, to) = if *condition == crate::TriggerObservationCondition::LeavesWithoutDying {
        (Some(crate::AbilityZone::Battlefield), None)
    } else if *condition == crate::TriggerObservationCondition::Exploited {
        if trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Sacrifice {
            return false;
        }
        (Some(crate::AbilityZone::Battlefield), None)
    } else {
        (None, Some(crate::AbilityZone::Graveyard))
    };
    trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.from_zone == from
        && trigger.to_zone == to
}

/// Whether the trigger has no program but a condition of its event. The
/// observation condition narrows the same event, so both may apply.
fn only_event_condition(catalog: &DefinitionCatalog, trigger: &TriggerDefinition) -> bool {
    trigger.condition_program.is_none_or(|id| {
        catalog
            .program(id)
            .is_some_and(|program| program.kind == vizier_rules::ProgramKind::TriggerEventCondition)
    })
}

/// An observer of a card play watches a land play or a spell, and no more.
fn card_play_observer(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && matches!(
            trigger.event,
            crate::TriggerEventKind::LandPlayed | crate::TriggerEventKind::SpellCast
        )
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.subject == crate::TriggerSubject::Any
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        // A program beside the play is the intervening "if" (rule 603.4).
        && trigger.condition_program.is_none_or(|id| {
            catalog
                .program(id)
                .is_some_and(|program| program.kind == vizier_rules::ProgramKind::TriggerCondition)
        })
        && trigger.intervening_condition.is_none()
}

/// "Whenever this permanent becomes untapped", once in each turn.
fn limited_untap(ability: &crate::AbilityDefinition, trigger: &TriggerDefinition) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::BecomesUntapped
        && trigger.subject == crate::TriggerSubject::Source
        && trigger.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}

/// Whether the ability is a state trigger whose only other test is an
/// intervening-if program (rules 603.4 and 603.8).
fn plain_state_trigger(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
) -> bool {
    !(ability.kind != crate::AbilityKind::Triggered
        || trigger.event != crate::TriggerEventKind::StateTrigger
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != crate::TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some_and(|id| {
            catalog.program(id).is_none_or(|program| {
                !matches!(
                    program.kind,
                    vizier_rules::ProgramKind::TriggerCondition
                        | vizier_rules::ProgramKind::TriggerEventCondition
                )
            })
        })
        || !trigger.captures.is_empty())
}

/// Whether the ability is a state trigger that tests only a keyword of its
/// source.
fn keyword_state_trigger(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
    keyword: crate::KeywordAbilityId,
) -> bool {
    catalog.registries.keywords.get(keyword).is_some()
        && ability.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::StateTrigger
        && trigger.subject == crate::TriggerSubject::Any
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && trigger.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}

/// Whether the trigger watches losses of exactly this amount of life.
fn exact_life_loss(
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
    amount: u32,
) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::LifeChange
        && trigger.subject == crate::TriggerSubject::SimultaneousMatching
        && amount > 0
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}

/// The events whose history keeps a fact for each object: a tap, a placement
/// of counters or a targeting.
fn records_one_object(event: crate::TriggerEventKind) -> bool {
    matches!(
        event,
        crate::TriggerEventKind::BecomesTarget
            | crate::TriggerEventKind::PermanentTapped
            | crate::TriggerEventKind::CountersPlaced(_)
            | crate::TriggerEventKind::AnyCountersPlaced
    )
}

pub(super) fn validate_trigger(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<(), ArtifactError> {
    let Some(condition) = &trigger.observation_condition else {
        return Ok(());
    };
    if let crate::TriggerObservationCondition::SourceHasKeyword(keyword) = condition {
        return keyword_state_trigger(catalog, ability, trigger, *keyword)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::HauntedCreatureDies = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && ability.active_zones.zones == [crate::AbilityZone::Exile]
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.subject == crate::TriggerSubject::Any
            && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
            && trigger.additional_events.is_empty())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::FromSourceControllersZone = condition {
        return source_zone_observer(ability, trigger)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::ToSourceControllersZone = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && matches!(
                trigger.to_zone,
                Some(
                    crate::AbilityZone::Graveyard
                        | crate::AbilityZone::Hand
                        | crate::AbilityZone::Library
                )
            )
            && trigger.additional_events.is_empty())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::SourceSaddled = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.additional_events.is_empty())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
    | crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_) = condition
    {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let Some(watches) = cast_or_target_observer(catalog, ability, trigger, condition)? {
        return watches.then_some(()).ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::ManaSpentReaches(amount) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event
                == crate::TriggerEventKind::PlayerAction(crate::PlayerAction::Expend)
            && *amount > 0
            && trigger.additional_events.is_empty()
            && only_event_condition(catalog, trigger)
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::LeavesWithoutDying
    | crate::TriggerObservationCondition::OriginNotBattlefield
    | crate::TriggerObservationCondition::Exploited = condition
    {
        return (ability.kind == crate::AbilityKind::Triggered
            && excluded_zone_change(condition, trigger)
            && only_event_condition(catalog, trigger)
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    // The observation reads the attacks of this turn. An intervening "if" is
    // a separate test of the trigger (rule 603.4), so both can apply.
    if let crate::TriggerObservationCondition::FirstForObjectThisTurn = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && records_one_object(trigger.event)
            && trigger.additional_events.is_empty()
            && only_event_condition(catalog, trigger)
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::FirstAttackThisTurn = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.subject == crate::TriggerSubject::Source)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    // The observation reads the cause of the discard. An intervening "if" is
    // a separate test of the trigger, at the event and again at resolution
    // (rule 603.4), so both can apply.
    if let crate::TriggerObservationCondition::CausedByOpponent = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::ZoneChange)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::CausedByOpponentToOwnZone = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.to_zone == Some(crate::AbilityZone::Graveyard))
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::CountersBy(scope) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.watches_counters()
            && matches!(
                scope,
                crate::TriggerControllerScope::SourceController
                    | crate::TriggerControllerScope::OpponentOfSourceController
            )
            && only_event_condition(catalog, trigger)
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::LifeLostExactly(amount) = condition {
        return exact_life_loss(ability, trigger, *amount)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::CounterTotalReaches(total) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && matches!(trigger.event, crate::TriggerEventKind::CountersPlaced(_))
            && trigger.subject == crate::TriggerSubject::Source
            && *total > 0
            && trigger.additional_events.is_empty()
            && only_event_condition(catalog, trigger)
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if *condition == crate::TriggerObservationCondition::ExceptFirstDrawOfDrawStep {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.observes(crate::TriggerEventKind::DrawCard)
            && trigger.step.is_none()
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none()
            && trigger.object_filter.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::DrawOrdinal(ordinal) = condition {
        return draw_ordinal_observer(catalog, ability, trigger, *ordinal)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if condition.marks_card_play() {
        return card_play_observer(catalog, ability, trigger)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if *condition == crate::TriggerObservationCondition::OnlyOnceEachTurn {
        return limited_untap(ability, trigger)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    // The subject admission owns the group and its predicate. The attackers
    // that stay unblocked also form groups by their defender (rule 509.3g).
    if let crate::TriggerObservationCondition::AttackGroup { .. } = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event.names_attackers()
            && trigger.subject == crate::TriggerSubject::SimultaneousMatching)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::DeclaredAttackers { .. }
    | crate::TriggerObservationCondition::DeclaredAttackersBeside { .. } = condition
    {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.subject == crate::TriggerSubject::SimultaneousMatching)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    // Only the tap of a permanent can be the tap of a declared attacker.
    if *condition == crate::TriggerObservationCondition::NotDeclaredAsAttacker {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::PermanentTapped
            && trigger.additional_events.is_empty())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    // The subject admission owns the watch and its predicate.
    if let crate::TriggerObservationCondition::DamagedPermanent(_)
    | crate::TriggerObservationCondition::RecipientDamageEquals(_)
    | crate::TriggerObservationCondition::DamageEqualsToughness(_) = condition
    {
        return (ability.kind == crate::AbilityKind::Triggered
            && matches!(trigger.subject, crate::TriggerSubject::MatchingDamage(watch) if watch.permanents))
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    // The subject admission owns the act of one object on another.
    if let crate::TriggerObservationCondition::ActsOn(_) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && matches!(trigger.event, crate::TriggerEventKind::ObjectAct(_)))
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    let crate::TriggerObservationCondition::PermanentSet(condition) = condition else {
        // A condition without an arm here has no admission, so no pack holds it.
        return Err(ArtifactError::InvalidReference);
    };
    validate(catalog, ability, condition)?;
    plain_state_trigger(catalog, ability, trigger)
        .then_some(())
        .ok_or(ArtifactError::InvalidReference)
}

/// Whether an observer of a move from a zone of the source's controller is sound.
fn source_zone_observer(ability: &crate::AbilityDefinition, trigger: &TriggerDefinition) -> bool {
    use crate::AbilityZone::{Battlefield, Exile, Graveyard, Hand, Library};

    if trigger.observes_graveyard_activation() {
        return ability.kind == crate::AbilityKind::Triggered
            && ability.active_zones.zones == [Battlefield];
    }
    let entry = matches!(trigger.from_zone, Some(Graveyard | Hand | Library))
        && trigger.to_zone == Some(Battlefield);
    // Rule 603.10a uses the ability of the departing graveyard object.
    let departure = ability.active_zones.zones == [Graveyard]
        && trigger.from_zone == Some(Graveyard)
        && matches!(trigger.to_zone, Some(Hand | Library | Exile));
    ability.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.subject == crate::TriggerSubject::Source
        && (entry || departure)
        && trigger.additional_events.is_empty()
}

/// Whether an observer of the Nth card that a player draws is sound.
fn draw_ordinal_observer(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
    ordinal: u32,
) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::DrawCard
        && ordinal > 0
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && trigger.subject == crate::TriggerSubject::Any
        && !trigger.exclude_source
        && matches!(
            trigger.captures.as_slice(),
            [] | [crate::TriggerCapture::DrawingPlayer]
        )
        && only_event_condition(catalog, trigger)
        && trigger.intervening_condition.is_none()
}

/// Whether a condition on the cast spell or on a target watches that event, if it is one.
fn cast_or_target_observer(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    trigger: &TriggerDefinition,
    condition: &crate::TriggerObservationCondition,
) -> Result<Option<bool>, ArtifactError> {
    if matches!(
        condition,
        crate::TriggerObservationCondition::SpellManaValueParity { .. }
            | crate::TriggerObservationCondition::SpellManaValueAtMost(_)
            | crate::TriggerObservationCondition::SpellManaValueAtLeast(_)
            | crate::TriggerObservationCondition::SpellCastOutsideHand
            | crate::TriggerObservationCondition::SpellCastFromHand
    ) {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && only_event_condition(catalog, trigger)
                && trigger.intervening_condition.is_none(),
        ));
    }
    if matches!(
        condition,
        crate::TriggerObservationCondition::SpellCardProperty(_)
    ) {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty(),
        ));
    }
    if *condition == crate::TriggerObservationCondition::SpellNameInCasterGraveyard {
        let spell = if let Some(crate::TargetPredicate::SpellTypes(types)) = &trigger.object_filter
        {
            validate_canonical_ids(types, catalog.registries.card_types.entries().len(), true)?;
            true
        } else {
            trigger.object_filter == Some(crate::TargetPredicate::Spell)
        };
        return Ok(Some(
            spell
                && ability.kind == crate::AbilityKind::Triggered
                && ability.active_zones.zones == [crate::AbilityZone::Battlefield]
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.subject == crate::TriggerSubject::Any
                && trigger.additional_events.is_empty()
                && trigger.step.is_none()
                && trigger.from_zone.is_none()
                && trigger.to_zone.is_none()
                && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
                && trigger.source_tap_condition == crate::SourceTapCondition::Any
                && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
                && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
                && !trigger.exclude_source
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none(),
        ));
    }
    if let crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) = condition {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::BecomesTarget
                && trigger.subject == crate::TriggerSubject::Source
                && trigger.controller_scope == crate::TriggerControllerScope::SourceController
                && *ordinal > 0
                && trigger.additional_events.is_empty()
                && trigger.step.is_none()
                && trigger.from_zone.is_none()
                && trigger.to_zone.is_none()
                && trigger.object_filter.is_none()
                && !trigger.exclude_source
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none(),
        ));
    }
    if let crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types) = condition {
        validate_canonical_ids(types, catalog.registries.card_types.entries().len(), true)?;
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && only_event_condition(catalog, trigger)
                && trigger.intervening_condition.is_none(),
        ));
    }
    if let crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { .. } = condition {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && trigger.object_filter.is_none()
                && matches!(
                    trigger.controller_scope,
                    crate::TriggerControllerScope::SourceController
                        | crate::TriggerControllerScope::OpponentOfSourceController
                ),
        ));
    }
    if let crate::TriggerObservationCondition::TurnSpellOrdinal { ordinal, .. } = condition {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && trigger.object_filter.is_none()
                && trigger.controller_scope == crate::TriggerControllerScope::Any
                && *ordinal > 0,
        ));
    }
    // The targeting observers test the cause of the target.
    if let crate::TriggerObservationCondition::StackCause {
        kind,
        controller,
        spell,
    } = condition
    {
        // A life gain reads the spell or ability that resolves, and its
        // scope names the player who gains.
        let targeting = trigger.event == crate::TriggerEventKind::BecomesTarget
            // The scope of a player observer names the targeted player.
            && (trigger.subject == crate::TriggerSubject::TargetedPlayer
                || matches!(
                    trigger.subject,
                    crate::TriggerSubject::Source | crate::TriggerSubject::Any
                ) && trigger.controller_scope == crate::TriggerControllerScope::Any);
        let gain = trigger.event == crate::TriggerEventKind::LifeGain
            && trigger.subject == crate::TriggerSubject::Any;
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && (targeting || gain)
                && trigger.additional_events.is_empty()
                && matches!(
                    controller,
                    crate::TriggerControllerScope::Any
                        | crate::TriggerControllerScope::SourceController
                        | crate::TriggerControllerScope::OpponentOfSourceController
                )
                && spell.as_deref().is_none_or(|predicate| {
                    let described = match kind {
                        crate::StackCauseKind::Any => None,
                        crate::StackCauseKind::Spells => Some(crate::TargetObjectDomain::Spell),
                        crate::StackCauseKind::Abilities => {
                            Some(crate::TargetObjectDomain::Permanent)
                        }
                    };
                    matches!(
                        predicate,
                        crate::TargetPredicate::ObjectMatching { domain, .. }
                            if Some(*domain) == described
                    )
                })
                && trigger.condition_program.is_none(),
        ));
    }
    if let crate::TriggerObservationCondition::SpellCastOrdinal(_) = condition {
        return Ok(Some(
            ability.kind == crate::AbilityKind::Triggered
                && trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && only_event_condition(catalog, trigger)
                && trigger.intervening_condition.is_none(),
        ));
    }
    Ok(None)
}

fn validate_choice_bindings(
    catalog: &DefinitionCatalog,
    owner: crate::AbilityOwner,
    predicate: &PermanentSetPredicate,
) -> Result<(), ArtifactError> {
    let player_slot = match predicate.controller {
        Some(PermanentSetController::SourceChosenPlayer { slot }) => Some(slot),
        _ => None,
    };
    let color_slot = match predicate.color {
        Some(PermanentSetColor::SourceChosenColor { slot }) => Some(slot),
        _ => None,
    };
    if player_slot.is_none() && color_slot.is_none() {
        return Ok(());
    }
    let mut declarations = None;
    for id in catalog
        .intrinsic_abilities(owner)
        .ok_or(ArtifactError::InvalidReference)?
    {
        let ability = catalog
            .ability(*id)
            .ok_or(ArtifactError::InvalidReference)?;
        let choices = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
            .and_then(|program| crate::decode_static_operation(program).ok())
            .map(|operation| operation.entry_value_choices())
            .unwrap_or_default();
        if !choices.is_empty() && declarations.replace(choices).is_some() {
            return Err(ArtifactError::InvalidReference);
        }
    }
    let choices = declarations.ok_or(ArtifactError::InvalidReference)?;
    for (slot, kind) in [
        (player_slot, crate::EntryValueKind::Opponent),
        (color_slot, crate::EntryValueKind::Color),
    ] {
        if slot.is_some_and(|slot| {
            usize::from(slot) >= choices.iter().filter(|choice| **choice == kind).count()
        }) {
            return Err(ArtifactError::InvalidReference);
        }
    }
    Ok(())
}

fn decode_scope(tag: u8) -> Result<(bool, Option<SourceControllerTurnScope>, bool), ArtifactError> {
    Ok(match tag {
        0 => (false, None, false),
        1 => (true, None, false),
        2 => (false, Some(SourceControllerTurnScope::ActivePlayer), false),
        3 => (
            false,
            Some(SourceControllerTurnScope::NonActivePlayer),
            false,
        ),
        4 => (true, Some(SourceControllerTurnScope::ActivePlayer), false),
        5 => (
            true,
            Some(SourceControllerTurnScope::NonActivePlayer),
            false,
        ),
        6 => (false, None, true),
        7 => (true, None, true),
        8 => (false, Some(SourceControllerTurnScope::ActivePlayer), true),
        9 => (
            false,
            Some(SourceControllerTurnScope::NonActivePlayer),
            true,
        ),
        10 => (true, Some(SourceControllerTurnScope::ActivePlayer), true),
        11 => (true, Some(SourceControllerTurnScope::NonActivePlayer), true),
        tag => return Err(unknown("permanent-set condition scope", tag)),
    })
}
