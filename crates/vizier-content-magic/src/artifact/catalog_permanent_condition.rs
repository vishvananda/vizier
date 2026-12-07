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
            | PermanentSetQuantifier::SourceControllerLifeAtMost(_)
            | PermanentSetQuantifier::SourceControllerGainedLifeThisTurn
    ) && condition.predicate != PermanentSetPredicate::default()
    {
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
            | PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
            | PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(_)
            | PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(_)
            | PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(_)
    ) && (condition.negated || condition.predicate.constrains_permanents())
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

#[path = "catalog_turn_type_condition.rs"]
pub(crate) mod turn_type;

pub(super) fn validate_static(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    contribution: &StaticContribution,
) -> Result<(), ArtifactError> {
    let Some(condition) = &contribution.condition else {
        return Ok(());
    };
    validate(catalog, ability, condition)?;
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
                    ) && !turn_type::permits(condition, contribution, operation)
                        && !permits_graveyard_blocker_limit(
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

// A source-local combat restriction guarded only by its controller's graveyard
// cannot recursively depend on the affected battlefield characteristics.
fn permits_graveyard_blocker_limit(
    condition: &PermanentSetCondition,
    contribution: &StaticContribution,
    operation: &crate::StaticOperation,
    creature: Option<crate::CardTypeId>,
) -> bool {
    matches!(
        operation,
        crate::StaticOperation::CantBeBlockedByMoreThanOne
    ) && matches!(
        condition.quantifier,
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(_)
    ) && !condition.negated
        && condition.predicate == PermanentSetPredicate::default()
        && contribution.selector.object_relation == crate::StaticObjectRelation::Source
        && (contribution.selector.permanent_types.is_empty()
            || creature.is_some_and(|id| contribution.selector.permanent_types == [id]))
        && contribution.selector.excluded_permanent_types.is_empty()
        && contribution.selector.subtypes.is_empty()
        && contribution.selector.supertype.is_none()
        && contribution.selector.color.is_none()
        && contribution.selector.with_counter.is_none()
        && contribution.selector.tapped.is_none()
        && contribution.selector.source_tapped.is_none()
        && !contribution.selector.attacking
        && !contribution.selector.blocking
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
        return (catalog.registries.keywords.get(*keyword).is_some()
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
            && trigger.intervening_condition.is_none())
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
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.from_zone.is_some_and(|zone| {
                matches!(
                    zone,
                    crate::AbilityZone::Graveyard
                        | crate::AbilityZone::Hand
                        | crate::AbilityZone::Library
                )
            })
            && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.additional_events.is_empty())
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
    if matches!(
        condition,
        crate::TriggerObservationCondition::SpellManaValueParity { .. }
            | crate::TriggerObservationCondition::SpellManaValueAtMost(_)
            | crate::TriggerObservationCondition::SpellCastOutsideHand
    ) {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if matches!(
        condition,
        crate::TriggerObservationCondition::SpellCardProperty(_)
    ) {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.additional_events.is_empty())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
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
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::DrawOrdinal(ordinal) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::DrawCard
            && *ordinal > 0
            && trigger.additional_events.is_empty()
            && trigger.step.is_none()
            && trigger.from_zone.is_none()
            && trigger.to_zone.is_none()
            && trigger.object_filter.is_none()
            && trigger.subject == crate::TriggerSubject::Any
            && !trigger.exclude_source
            && trigger.captures.is_empty()
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types) = condition {
        validate_canonical_ids(types, catalog.registries.card_types.entries().len(), true)?;
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.additional_events.is_empty()
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { ordinal, .. } = condition
    {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.additional_events.is_empty()
            && trigger.object_filter.is_none()
            && matches!(
                trigger.controller_scope,
                crate::TriggerControllerScope::SourceController
                    | crate::TriggerControllerScope::OpponentOfSourceController
            )
            && *ordinal > 0)
            .then_some(())
            .ok_or(ArtifactError::InvalidReference);
    }
    if let crate::TriggerObservationCondition::SpellCastOrdinal(ordinal) = condition {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::SpellCast
            && *ordinal > 0
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    if *condition == crate::TriggerObservationCondition::OnlyOnceEachTurn {
        return (ability.kind == crate::AbilityKind::Triggered
            && trigger.event == crate::TriggerEventKind::BecomesUntapped
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.additional_events.is_empty()
            && trigger.condition_program.is_none()
            && trigger.intervening_condition.is_none())
        .then_some(())
        .ok_or(ArtifactError::InvalidReference);
    }
    let crate::TriggerObservationCondition::PermanentSet(condition) = condition else {
        unreachable!("all observation conditions are covered");
    };
    validate(catalog, ability, condition)?;
    if ability.kind != crate::AbilityKind::Triggered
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
        || trigger.condition_program.is_some()
        || !trigger.captures.is_empty()
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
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
        if let Some(crate::StaticOperation::EntersChooseValues { choices }) = ability
            .programs
            .replacement
            .and_then(|id| catalog.program(id))
            .and_then(|program| crate::decode_static_operation(program).ok())
            && declarations.replace(choices).is_some()
        {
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
