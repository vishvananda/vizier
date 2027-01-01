#[path = "catalog_resolution_payment.rs"]
mod resolution_payment;
pub(super) use resolution_payment::{decode_resolution_payment, encode_resolution_payment};
#[path = "catalog_number.rs"]
mod number;
#[path = "catalog_values_reflexive_payment.rs"]
mod reflexive_payment;
#[cfg(test)]
pub(super) use number::tests::source_counter_counts_have_a_distinct_stable_tag;
pub(super) use number::{decode_number, encode_number};
#[path = "catalog_target_teamwork.rs"]
mod target_teamwork;
#[path = "catalog_trigger_capture.rs"]
mod trigger_capture;
pub(super) use vizier_content_codec::encode_vec;
#[path = "catalog_target_gift.rs"]
mod target_gift;
#[path = "catalog_target_stack.rs"]
mod target_stack;
#[path = "catalog_trigger_condition.rs"]
mod trigger_condition;
#[path = "catalog_trigger_observation.rs"]
pub(super) mod trigger_observation;
use super::resolution_number::{
    decode_expression as decode_resolution_number_expression,
    encode_expression as encode_resolution_number_expression,
};
use super::{
    AbilityLink, AbilityLinkRole, AbilityPrograms, AbilityTrait, ArtifactError, BTreeSet, ColorSet,
    Decoder, DenseId, Encoder, ManaKind, ManaSymbol, NumberExpr, TargetGroupDefinition,
    TriggerDefinition, TypeLine, ZonePredicate, ability_trait_tag, ability_zone_tag,
    decode_ability_trait, decode_ability_zone, decode_mana_kind, decode_source_tap_condition,
    decode_trigger_controller_scope, decode_trigger_event, decode_trigger_step, mana_kind_tag,
    source_tap_condition_tag, trigger_controller_scope_tag, trigger_event_tag, trigger_step_tag,
    unknown,
};
use crate::ManaColor;
#[cfg(test)]
#[path = "catalog_colored_number_tests.rs"]
pub(super) mod colored_number_tests;
#[cfg(test)]
#[path = "catalog_domain_number_tests.rs"]
pub(super) mod domain_number_tests;
#[cfg(test)]
#[path = "catalog_graveyard_number_tests.rs"]
pub(super) mod graveyard_number_tests;
#[path = "catalog_trigger_player.rs"]
mod trigger_player;
use trigger_player::{decode_trigger_player, encode_trigger_player};
#[path = "catalog_values_compound_payment.rs"]
mod compound_payment;
#[path = "catalog_values_counter_placement.rs"]
mod counter_placement;
#[path = "catalog_resolution_payment_ice.rs"]
mod ice;
#[path = "catalog_values_static_contribution.rs"]
mod static_contribution;
#[path = "catalog_values_target_attached.rs"]
mod target_attached;
#[path = "catalog_values_target_fight.rs"]
mod target_fight;
#[path = "catalog_values_target_groups.rs"]
mod target_groups;
#[path = "catalog_target_predicate.rs"]
mod target_predicate;
#[path = "catalog_values_target_union.rs"]
mod target_union;
#[path = "catalog_values_zone_characteristics.rs"]
mod zone_characteristics;
pub(super) use static_contribution::{decode_static_contribution, encode_static_contribution};
#[path = "catalog_trigger_subject.rs"]
mod trigger_subject;
pub(super) use target_groups::{decode_target, encode_target};
#[cfg(test)]
pub(super) use trigger_subject::tests::source_union_tag_round_trips_and_preserves_previous_tags;
pub(super) fn encode_program_bindings(
    encoder: &mut Encoder,
    programs: &AbilityPrograms,
) -> Result<(), ArtifactError> {
    encode_option_id(encoder, programs.condition)?;
    encode_option_id(encoder, programs.cost)?;
    encode_option_id(encoder, programs.resolution)?;
    encode_option_id(encoder, programs.replacement)?;
    encode_ids(encoder, &programs.continuous)
}
pub(super) fn decode_program_bindings(
    decoder: &mut Decoder<'_>,
) -> Result<AbilityPrograms, ArtifactError> {
    Ok(AbilityPrograms {
        condition: decode_option_id(decoder)?,
        cost: decode_option_id(decoder)?,
        resolution: decode_option_id(decoder)?,
        replacement: decode_option_id(decoder)?,
        continuous: decode_ids(decoder)?,
        event_body: None,
    })
}
pub(super) fn encode_mana_symbol(
    encoder: &mut Encoder,
    symbol: &ManaSymbol,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    match symbol {
        ManaSymbol::Generic(value) => {
            encoder.u8(1);
            encoder.u32(*value);
        }
        ManaSymbol::Kind(kind) => {
            encoder.u8(2);
            encoder.u8(mana_kind_tag(*kind));
        }
        ManaSymbol::Variable => encoder.u8(3),
        ManaSymbol::Snow => encoder.u8(4),
        ManaSymbol::Hybrid(left, right) => {
            encoder.u8(5);
            encoder.u8(mana_kind_tag(*left));
            encoder.u8(mana_kind_tag(*right));
        }
        ManaSymbol::Phyrexian(kind) => {
            encoder.u8(6);
            encoder.u8(mana_kind_tag(*kind));
        }
        ManaSymbol::GenericHybrid(value, kind) => {
            encoder.u8(7);
            encoder.u8(*value);
            encoder.u8(mana_kind_tag(*kind));
        }
        ManaSymbol::PhyrexianHybrid(left, right) => {
            encoder.u8(17);
            encoder.u8(mana_kind_tag(*left));
            encoder.u8(mana_kind_tag(*right));
        }
    }
    Ok(())
}
pub(super) fn decode_mana_symbol(decoder: &mut Decoder<'_>) -> Result<ManaSymbol, ArtifactError> {
    Ok(match decoder.u8()? {
        1 => ManaSymbol::Generic(decoder.u32()?),
        2 => ManaSymbol::Kind(decode_mana_kind(decoder.u8()?)?),
        3 => ManaSymbol::Variable,
        4 => ManaSymbol::Snow,
        5 => ManaSymbol::Hybrid(
            decode_mana_kind(decoder.u8()?)?,
            decode_mana_kind(decoder.u8()?)?,
        ),
        6 => ManaSymbol::Phyrexian(decode_mana_kind(decoder.u8()?)?),
        7 => ManaSymbol::GenericHybrid(decoder.u8()?, decode_mana_kind(decoder.u8()?)?),
        17 => ManaSymbol::PhyrexianHybrid(
            decode_mana_kind(decoder.u8()?)?,
            decode_mana_kind(decoder.u8()?)?,
        ),
        tag => return Err(unknown("mana_symbol", tag)),
    })
}
pub(super) fn encode_zones(
    encoder: &mut Encoder,
    zones: &ZonePredicate,
) -> Result<(), ArtifactError> {
    encoder.len(zones.zones.len())?;
    for zone in &zones.zones {
        encoder.u8(ability_zone_tag(*zone));
    }
    Ok(())
}
pub(super) fn decode_zones(decoder: &mut Decoder<'_>) -> Result<ZonePredicate, ArtifactError> {
    Ok(ZonePredicate {
        zones: decoder.vec(|decoder| decode_ability_zone(decoder.u8()?))?,
    })
}
#[path = "catalog_class.rs"]
pub(super) mod class;
use class::{decode_class_event, encode_class_event};
pub(super) fn encode_trigger(
    encoder: &mut Encoder,
    trigger: &TriggerDefinition,
) -> Result<(), ArtifactError> {
    encode_class_event(encoder, trigger.event);
    encode_vec(encoder, &trigger.additional_events, |encoder, event| {
        encode_class_event(encoder, *event);
        Ok(())
    })?;
    encoder.option(trigger.step.as_ref(), |encoder, step| {
        encoder.u8(trigger_step_tag(*step));
        Ok(())
    })?;
    encoder.u8(source_tap_condition_tag(trigger.source_tap_condition));
    encoder.u8(match trigger.activation_cost_filter {
        crate::TriggerActivationCostFilter::Any => 1,
        crate::TriggerActivationCostFilter::DoesNotTapSource => 2,
        crate::TriggerActivationCostFilter::TapsSource => 3,
    });
    encoder.u8(match trigger.activation_kind_filter {
        crate::TriggerActivationKindFilter::Any => 1,
        crate::TriggerActivationKindFilter::Mana => 2,
        crate::TriggerActivationKindFilter::NonMana => 3,
        crate::TriggerActivationKindFilter::Loyalty => 4,
        crate::TriggerActivationKindFilter::Exhaust => 5,
        crate::TriggerActivationKindFilter::PowerUp => 6,
        crate::TriggerActivationKindFilter::ManaOfChosenColor => 7,
        crate::TriggerActivationKindFilter::Keyword(mask) => 32 + mask,
    });
    encode_option_id(encoder, trigger.condition_program)?;
    encoder.option(
        trigger.intervening_condition.as_ref(),
        trigger_condition::encode,
    )?;
    encoder.option(trigger.from_zone.as_ref(), |encoder, zone| {
        encoder.u8(ability_zone_tag(*zone));
        Ok(())
    })?;
    encoder.option(trigger.to_zone.as_ref(), |encoder, zone| {
        encoder.u8(ability_zone_tag(*zone));
        Ok(())
    })?;
    encoder.u8(trigger.zone_change_reason.tag());
    encoder.option(trigger.object_filter.as_ref(), |encoder, predicate| {
        encode_target_predicate(encoder, predicate)
    })?;
    encoder.u8(trigger_controller_scope_tag(trigger.controller_scope));
    encoder.bool(trigger.exclude_source);
    encoder.u8(trigger_subject::tag(trigger.subject));
    if let crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(subtype) = trigger.subject {
        encode_id(encoder, subtype);
    }
    if let crate::TriggerSubject::MatchingDamage(watch) = trigger.subject
        && watch.fixed_tag().is_none()
    {
        encoder.u16(watch.code());
    }
    encode_vec(encoder, &trigger.captures, |encoder, capture| {
        trigger_capture::encode(encoder, capture);
        Ok(())
    })?;
    trigger_observation::encode(encoder, trigger.observation_condition.as_ref())?;
    Ok(())
}
pub(super) fn encode_resolution_object_choice(
    encoder: &mut Encoder,
    choice: Option<&crate::ResolutionObjectChoiceDefinition>,
) -> Result<(), ArtifactError> {
    encoder.option(choice, |encoder, choice| {
        encode_target_predicate(encoder, &choice.predicate)?;
        encode_trigger_player(encoder, choice.source_player);
        encode_trigger_player(encoder, choice.chooser);
        encoder.u16(choice.minimum);
        encoder.u16(choice.maximum);
        encoder.bool(choice.reveal);
        Ok(())
    })
}

pub(super) fn encode_resolution_sacrifice(
    encoder: &mut Encoder,
    sacrifice: Option<&crate::ResolutionSacrificeDefinition>,
) -> Result<(), ArtifactError> {
    encoder.option(sacrifice, |encoder, sacrifice| {
        encode_target_predicate(encoder, &sacrifice.predicate)?;
        encode_trigger_player(encoder, sacrifice.controller);
        encoder.u8(match (sacrifice.chooser, sacrifice.source_only) {
            (crate::ResolutionSacrificeChooser::Controller, false) => 1,
            (crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController, false) => 2,
            (crate::ResolutionSacrificeChooser::Controller, true) => 3,
            (crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController, true) => 4,
        } + if sacrifice.unless_opponent_counters.is_some() {
            4
        } else {
            0
        });
        if let Some(condition) = sacrifice.unless_opponent_counters {
            encoder.u8(super::counter_kind_tag(condition.counter));
            encoder.u32(condition.count);
        }
        encoder.bool(sacrifice.exclude_source);
        encoder.u16(sacrifice.minimum);
        encoder.u8(match sacrifice.effect_on {
            crate::ResolutionSacrificeOutcome::Sacrificed => 1,
            crate::ResolutionSacrificeOutcome::Unavailable => 2,
            crate::ResolutionSacrificeOutcome::Always => 3,
            crate::ResolutionSacrificeOutcome::Declined => 4,
            crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable => 5,
        });
        Ok(())
    })
}

pub(super) fn decode_trigger(
    decoder: &mut Decoder<'_>,
    includes_required_supertypes: bool,
) -> Result<TriggerDefinition, ArtifactError> {
    Ok(TriggerDefinition {
        event: decode_class_event(decoder)?,
        additional_events: decoder.vec(decode_class_event)?,
        step: decoder.option(|decoder| decode_trigger_step(decoder.u8()?))?,
        source_tap_condition: decode_source_tap_condition(decoder.u8()?)?,
        activation_cost_filter: match decoder.u8()? {
            1 => crate::TriggerActivationCostFilter::Any,
            2 => crate::TriggerActivationCostFilter::DoesNotTapSource,
            3 => crate::TriggerActivationCostFilter::TapsSource,
            tag => return Err(unknown("trigger activation cost filter", tag)),
        },
        activation_kind_filter: match decoder.u8()? {
            1 => crate::TriggerActivationKindFilter::Any,
            2 => crate::TriggerActivationKindFilter::Mana,
            3 => crate::TriggerActivationKindFilter::NonMana,
            4 => crate::TriggerActivationKindFilter::Loyalty,
            5 => crate::TriggerActivationKindFilter::Exhaust,
            6 => crate::TriggerActivationKindFilter::PowerUp,
            7 => crate::TriggerActivationKindFilter::ManaOfChosenColor,
            tag @ 33..=63 => crate::TriggerActivationKindFilter::Keyword(tag - 32),
            tag => return Err(unknown("trigger activation kind filter", tag)),
        },
        condition_program: decode_option_id(decoder)?,
        intervening_condition: decoder.option(trigger_condition::decode)?,
        from_zone: decoder.option(|decoder| decode_ability_zone(decoder.u8()?))?,
        to_zone: decoder.option(|decoder| decode_ability_zone(decoder.u8()?))?,
        zone_change_reason: match decoder.u8()? {
            1 => crate::ZoneChangeReasonFilter::Any,
            2 => crate::ZoneChangeReasonFilter::Sacrifice,
            3 => crate::ZoneChangeReasonFilter::NotSacrifice,
            4 => crate::ZoneChangeReasonFilter::Discard,
            5 => crate::ZoneChangeReasonFilter::DiesOrExiled,
            6 => crate::ZoneChangeReasonFilter::ExploitedBySource,
            7 => crate::ZoneChangeReasonFilter::Cycling,
            8 => crate::ZoneChangeReasonFilter::Mill,
            9 => crate::ZoneChangeReasonFilter::MillByEachPlayer,
            10 => crate::ZoneChangeReasonFilter::WhileControllerActivatesCraft,
            tag => return Err(unknown("zone-change reason filter", tag)),
        },
        object_filter: decoder.option(decode_target_predicate)?,
        controller_scope: decode_trigger_controller_scope(decoder.u8()?)?,
        exclude_source: decoder.bool()?,
        subject: {
            let tag = decoder.u8()?;
            if tag == 33 {
                crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(decode_id(decoder)?)
            } else if tag == crate::DamageWatch::CODED_TAG {
                crate::DamageWatch::from_code(decoder.u16()?)
                    .map(crate::TriggerSubject::MatchingDamage)
                    .ok_or(ArtifactError::InvalidReference)?
            } else {
                trigger_subject::from_tag(tag).ok_or_else(|| unknown("trigger subject", tag))?
            }
        },
        captures: decoder.vec(trigger_capture::decode)?,
        observation_condition: trigger_observation::decode(decoder, includes_required_supertypes)?,
    })
}

pub(super) fn decode_resolution_object_choice(
    decoder: &mut Decoder<'_>,
) -> Result<Option<crate::ResolutionObjectChoiceDefinition>, ArtifactError> {
    decoder.option(|decoder| {
        Ok(crate::ResolutionObjectChoiceDefinition {
            predicate: decode_target_predicate(decoder)?,
            source_player: decode_trigger_player(decoder)?,
            chooser: decode_trigger_player(decoder)?,
            minimum: decoder.u16()?,
            maximum: decoder.u16()?,
            reveal: decoder.bool()?,
        })
    })
}

pub(super) fn decode_resolution_sacrifice(
    decoder: &mut Decoder<'_>,
) -> Result<Option<crate::ResolutionSacrificeDefinition>, ArtifactError> {
    decoder.option(|decoder| {
        let predicate = decode_target_predicate(decoder)?;
        let controller = decode_trigger_player(decoder)?;
        let chooser_tag = decoder.u8()?;
        let conditional = (5..=8).contains(&chooser_tag);
        let (chooser, source_only) = match if conditional {
            chooser_tag - 4
        } else {
            chooser_tag
        } {
            1 => (crate::ResolutionSacrificeChooser::Controller, false),
            2 => (
                crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController,
                false,
            ),
            3 => (crate::ResolutionSacrificeChooser::Controller, true),
            4 => (
                crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController,
                true,
            ),
            tag => return Err(unknown("resolution sacrifice chooser", tag)),
        };
        let unless_opponent_counters = if conditional {
            Some(crate::OpponentCounterThreshold {
                counter: super::decode_counter_kind(decoder.u8()?)?,
                count: decoder.u32()?,
            })
        } else {
            None
        };
        let exclude_source = decoder.bool()?;
        let minimum = decoder.u16()?;
        let effect_on = match decoder.u8()? {
            1 => crate::ResolutionSacrificeOutcome::Sacrificed,
            2 => crate::ResolutionSacrificeOutcome::Unavailable,
            3 => crate::ResolutionSacrificeOutcome::Always,
            4 => crate::ResolutionSacrificeOutcome::Declined,
            5 => crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable,
            tag => return Err(unknown("resolution sacrifice outcome", tag)),
        };
        Ok(crate::ResolutionSacrificeDefinition {
            unless_opponent_counters,
            predicate,
            controller,
            chooser,
            exclude_source,
            source_only,
            minimum,
            effect_on,
        })
    })
}

pub(super) const fn mana_color_tag(value: ManaColor) -> u8 {
    match value {
        ManaColor::White => 1,
        ManaColor::Blue => 2,
        ManaColor::Black => 3,
        ManaColor::Red => 4,
        ManaColor::Green => 5,
        ManaColor::Colorless => 6,
    }
}

pub(super) fn decode_mana_color(tag: u8) -> Result<ManaColor, ArtifactError> {
    match tag {
        1 => Ok(ManaColor::White),
        2 => Ok(ManaColor::Blue),
        3 => Ok(ManaColor::Black),
        4 => Ok(ManaColor::Red),
        5 => Ok(ManaColor::Green),
        6 => Ok(ManaColor::Colorless),
        _ => Err(unknown("mana_color", tag)),
    }
}

pub(super) fn encode_target_predicate(
    encoder: &mut Encoder,
    predicate: &super::TargetPredicate,
) -> Result<(), ArtifactError> {
    if target_teamwork::encode(encoder, predicate)?
        || target_stack::encode(encoder, predicate)?
        || target_gift::encode(encoder, predicate)?
        || target_attached::encode(encoder, predicate)?
        || target_fight::encode(encoder, predicate)?
    {
        return Ok(());
    }
    encode_standard_target_predicate(encoder, predicate)
}

/// Event-object inputs read a recorded object and cannot read its controller's
/// present zones. List each number so additions require a fresh review.
fn event_object_number_supported(number: vizier_rules::ObjectNumber) -> bool {
    use vizier_rules::ObjectNumber;
    match number {
        ObjectNumber::Power
        | ObjectNumber::Toughness
        | ObjectNumber::ManaValue
        | ObjectNumber::ColorCount
        | ObjectNumber::PowerPlusToughness
        | ObjectNumber::BasePower
        | ObjectNumber::BaseToughness
        | ObjectNumber::CommandZoneCasts
        | ObjectNumber::ToxicValue => true,
        ObjectNumber::CastPositionThisTurn | ObjectNumber::ControllerGraveyardCardCount => false,
    }
}

/// The values that the predicate of a target reads, by position.
fn encode_target_inputs(
    encoder: &mut Encoder,
    inputs: &[crate::TargetPredicateInput],
) -> Result<(), ArtifactError> {
    encoder.len(inputs.len())?;
    for input in inputs {
        match input {
            crate::TargetPredicateInput::Source => encoder.u8(3),
            crate::TargetPredicateInput::Controller => encoder.u8(1),
            crate::TargetPredicateInput::Subtype(subtype) => {
                encoder.u8(2);
                encode_id(encoder, *subtype);
            }
            crate::TargetPredicateInput::ChosenX => encoder.u8(4),
            crate::TargetPredicateInput::EventPlayer => encoder.u8(6),
            crate::TargetPredicateInput::EventAmount => encoder.u8(7),
            crate::TargetPredicateInput::SourceTimesKicked => encoder.u8(12),
            crate::TargetPredicateInput::ControllerGraveyardSize => encoder.u8(15),
            crate::TargetPredicateInput::ScaledX { times, plus } => {
                encoder.u8(14);
                encoder.u8(*times);
                encoder.u8(*plus);
            }
            crate::TargetPredicateInput::SourceSuccessor => encoder.u8(8),
            crate::TargetPredicateInput::EventSuccessor => encoder.u8(13),
            crate::TargetPredicateInput::DefendingPlayer => encoder.u8(9),
            crate::TargetPredicateInput::ActivePlayer => encoder.u8(10),
            crate::TargetPredicateInput::EventObject(number) => {
                if !event_object_number_supported(*number) {
                    return Err(ArtifactError::InvalidReference);
                }
                encoder.u8(11);
                encoder.u8(number.tag());
            }
            crate::TargetPredicateInput::Counted { program, register } => {
                encoder.u8(5);
                encode_id(encoder, *program);
                encoder.u32(u32::from(*register));
            }
        }
    }
    Ok(())
}

fn decode_target_inputs(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<crate::TargetPredicateInput>, ArtifactError> {
    decoder.vec(|decoder| match decoder.u8()? {
        1 => Ok(crate::TargetPredicateInput::Controller),
        3 => Ok(crate::TargetPredicateInput::Source),
        2 => Ok(crate::TargetPredicateInput::Subtype(decode_id(decoder)?)),
        4 => Ok(crate::TargetPredicateInput::ChosenX),
        6 => Ok(crate::TargetPredicateInput::EventPlayer),
        7 => Ok(crate::TargetPredicateInput::EventAmount),
        12 => Ok(crate::TargetPredicateInput::SourceTimesKicked),
        15 => Ok(crate::TargetPredicateInput::ControllerGraveyardSize),
        14 => Ok(crate::TargetPredicateInput::ScaledX {
            times: decoder.u8()?,
            plus: decoder.u8()?,
        }),
        8 => Ok(crate::TargetPredicateInput::SourceSuccessor),
        13 => Ok(crate::TargetPredicateInput::EventSuccessor),
        9 => Ok(crate::TargetPredicateInput::DefendingPlayer),
        10 => Ok(crate::TargetPredicateInput::ActivePlayer),
        11 => vizier_rules::ObjectNumber::from_tag(decoder.u8()?)
            .filter(|number| event_object_number_supported(*number))
            .map(crate::TargetPredicateInput::EventObject)
            .ok_or(ArtifactError::InvalidReference),
        5 => Ok(crate::TargetPredicateInput::Counted {
            program: decode_id(decoder)?,
            register: u16::try_from(decoder.u32()?).map_err(|_| ArtifactError::InvalidReference)?,
        }),
        tag => Err(unknown("target_predicate_input", tag)),
    })
}

fn encode_standard_target_predicate(
    encoder: &mut Encoder,
    predicate: &super::TargetPredicate,
) -> Result<(), ArtifactError> {
    match predicate {
        super::TargetPredicate::UpToCount { count, inner } => {
            if !matches!(
                count,
                crate::TargetPredicateInput::ChosenX
                    | crate::TargetPredicateInput::Counted { .. }
                    | crate::TargetPredicateInput::SourceTimesKicked
                    | crate::TargetPredicateInput::ScaledX { .. }
                    | crate::TargetPredicateInput::EventAmount
            ) || matches!(inner.as_ref(), super::TargetPredicate::UpToCount { .. })
            {
                return Err(ArtifactError::InvalidReference);
            }
            encoder.u8(104);
            encode_target_inputs(encoder, std::slice::from_ref(count))?;
            encode_target_predicate(encoder, inner)?;
        }
        super::TargetPredicate::Related { relation, inner } => {
            if matches!(inner.as_ref(), super::TargetPredicate::UpToCount { .. }) {
                return Err(ArtifactError::InvalidReference);
            }
            encoder.u8(105);
            encode_target_relation(encoder, relation)?;
            encode_target_predicate(encoder, inner)?;
        }
        super::TargetPredicate::SameController(inner)
        | super::TargetPredicate::SameOwner(inner) => {
            // The count of a group wraps its relations.
            if matches!(inner.as_ref(), super::TargetPredicate::UpToCount { .. }) {
                return Err(ArtifactError::InvalidReference);
            }
            encoder.u8(
                if matches!(predicate, super::TargetPredicate::SameOwner(_)) {
                    103
                } else {
                    89
                },
            );
            encode_target_predicate(encoder, inner)?;
        }
        super::TargetPredicate::ObjectMatching { domain, predicate, inputs } => {
            encoder.u8(domain.predicate_tag());
            vizier_content_codec::encode_predicate(encoder, predicate)?;
            encode_target_inputs(encoder, inputs)?;
        }
        super::TargetPredicate::KindsMatching { kinds, inputs } => {
            encoder.u8(110);
            encoder.u8(u8::try_from(kinds.len()).map_err(|_| ArtifactError::InvalidReference)?);
            for (domain, predicate) in kinds {
                encoder.u8(domain.predicate_tag());
                vizier_content_codec::encode_predicate(encoder, predicate)?;
            }
            encode_target_inputs(encoder, inputs)?;
        }
        super::TargetPredicate::CapturedCombatDamageGraveyardSpell => encoder.u8(78),
        super::TargetPredicate::CapturedDamageRecipientCreature => encoder.u8(86),
        super::TargetPredicate::Any => encoder.u8(1),
        super::TargetPredicate::Player => encoder.u8(2),
        super::TargetPredicate::CreatureOrPlaneswalker => encoder.u8(70),
        super::TargetPredicate::PlayerOrPlaneswalker => encoder.u8(54),
        super::TargetPredicate::PlayerAttackedThisTurn => encoder.u8(57),
        super::TargetPredicate::PlayerHolding { program } => {
            encoder.u8(109);
            encode_id(encoder, *program);
        }
        super::TargetPredicate::OpponentPlayer => encoder.u8(20),
        super::TargetPredicate::OpponentPlayerOrPlaneswalker => encoder.u8(38),
        super::TargetPredicate::Spell => encoder.u8(4),
        super::TargetPredicate::SpellWithSingleTarget => encoder.u8(31),
        super::TargetPredicate::SpellNoncreature => encoder.u8(51),
        super::TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => {
            encoder.u8(55);
        }
        super::TargetPredicate::Permanent => encoder.u8(5),
        super::TargetPredicate::NonCommanderCreature => encoder.u8(85),
        super::TargetPredicate::PermanentNotEnchanted => encoder.u8(64),
        super::TargetPredicate::FaceDownCreature => encoder.u8(83),
        super::TargetPredicate::Historic => encoder.u8(87),
        super::TargetPredicate::PermanentTypes(card_types) => target_union::encode_permanent_types(encoder, card_types)?,
        super::TargetPredicate::SnowLand => encoder.u8(65),
        super::TargetPredicate::ActivatedAbilityFromSourceTypes(_) | super::TargetPredicate::ActivatedOrTriggeredAbility | super::TargetPredicate::StackObject(_) => unreachable!("stack target encoded above"),
        super::TargetPredicate::OpponentPermanentTypes(_) | super::TargetPredicate::GiftConditionalSpellTypes(_) => unreachable!("gift target encoded above"),
        super::TargetPredicate::SpellSubtypes(subtypes) => {
            encoder.u8(82);
            encode_ids(encoder, subtypes)?;
        }
        super::TargetPredicate::SpellTypes(card_types) => {
            encoder.u8(25);
            encode_ids(encoder, card_types)?;
        }
        super::TargetPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => {
            target_predicate::encode_spell_targeting_permanent(encoder, card_types, subtypes)?;
        }
        super::TargetPredicate::PermanentTypesMatchingTarget { .. }
        | super::TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. }
            | super::TargetPredicate::PermanentOtherThanTarget { .. }
        | super::TargetPredicate::PermanentTypesOtherThanTarget { .. }
        | super::TargetPredicate::PermanentTypesOtherThanAttachedObject(_) => unreachable!(),
        predicate @ super::TargetPredicate::SpellCharacteristics { .. } => {
            target_predicate::encode_spell_characteristics(encoder, predicate)?;
        }
        super::TargetPredicate::AttackingOrBlockingCreature => encoder.u8(59),
        super::TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types,
            aura_subtype,
        } => {
            encoder.u8(66);
            encode_ids(encoder, card_types)?;
            encoder.bool(aura_subtype.is_some());
            if let Some(aura_subtype) = aura_subtype {
                encoder.u32(aura_subtype.index());
            }
        }
        super::TargetPredicate::BlockingCreature => encoder.u8(7),
        super::TargetPredicate::BlockingCreatureControlledBy(controller) => {
            encoder.u8(52);
            super::target_controller::encode(encoder, *controller);
        }
        super::TargetPredicate::BlockedAttackingCreature => encoder.u8(36),
        super::TargetPredicate::CreatureBlockedBySource => encoder.u8(40),
        super::TargetPredicate::CreatureBlockingOrBlockedBySource => encoder.u8(67),
        super::TargetPredicate::CreatureDealtDamageThisTurn => encoder.u8(58),
        super::TargetPredicate::PermanentEnteredThisTurn { card_types, tokens_only } => {
            // Provisional; the catalog version must be allocated before publication.
            encoder.u8(93);
            encode_ids(encoder, card_types)?;
            encoder.bool(*tokens_only);
        }
        super::TargetPredicate::DefendingPlayerCreature => encoder.u8(19),
        super::TargetPredicate::AttackingSourceControllerCreature { excluded_keywords } => {
            encoder.u8(39);
            encode_ids(encoder, excluded_keywords)?;
        }
        super::TargetPredicate::DefendingPlayerPermanentTypes(card_types) => {
            encoder.u8(47);
            encode_ids(encoder, card_types)?;
        }
        super::TargetPredicate::TappedCreature => encoder.u8(10),
        super::TargetPredicate::TappedCreatureControlledBy(controller) => {
            encoder.u8(50);
            super::target_controller::encode(encoder, *controller);
        }
        super::TargetPredicate::UntappedCreatureControlledBy(controller) => {
            encoder.u8(63);
            super::target_controller::encode(encoder, *controller);
        }
        super::TargetPredicate::CreaturePowerAtMost(maximum) => encode_integer_predicate(encoder, 21, *maximum),
        super::TargetPredicate::CreaturePowerToughness { power, toughness } => {
            encoder.u8(45);
            encoder.i64(*power);
            encoder.i64(*toughness);
        }
        super::TargetPredicate::CreatureToughnessAtMost {
            maximum,
            controller,
        } => {
            encoder.u8(44);
            encoder.i64(*maximum);
            super::target_controller::encode(encoder, *controller);
        }
        super::TargetPredicate::PermanentColors(colors) => {
            encode_color_predicate(encoder, 11, colors)?;
        }
        super::TargetPredicate::PermanentTypeColors { card_types, colors } => {
            encoder.u8(35);
            encode_ids(encoder, card_types)?;
            encode_mana_colors(encoder, colors)?;
        }
        super::TargetPredicate::PermanentSubtypes(subtypes) => {
            target_union::encode_permanent_subtypes(encoder, subtypes)?;
        }
        super::TargetPredicate::PermanentTypesOrSubtypes { card_types, subtypes } => {
            target_union::encode(encoder, card_types, subtypes)?;
        }
        super::TargetPredicate::PermanentWithoutSubtypes(subtypes) => {
            target_union::encode_without_subtypes(encoder, subtypes)?;
        }
        super::TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) => {
            encoder.u8(22);
            encode_ids(encoder, subtypes)?;
        }
        predicate @ super::TargetPredicate::PermanentCharacteristics { .. } => {
            encode_permanent_characteristics(encoder, predicate)?;
        }
        super::TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => encoder.u8(41),
        super::TargetPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => {
            encoder.u8(37);
            encode_ids(encoder, required_types)?;
            encoder.u32(keyword.index());
        }
        super::TargetPredicate::SourceControllerPermanentTypes(card_types) => {
            encoder.u8(24);
            encode_ids(encoder, card_types)?;
        }
        predicate @ (super::TargetPredicate::PermanentAttachedToTypes { .. }
        | super::TargetPredicate::PermanentAttachedToTypesByController { .. }) => {
            target_predicate::encode_attachment_predicate(encoder, predicate)?;
        }
        super::TargetPredicate::TeamworkConditionalManaValue { .. } => unreachable!("teamwork target encoded above"),
        super::TargetPredicate::ObjectNumericComparison(comparison) => {
            super::target_encode::encode_numeric_comparison(encoder, comparison)?;
        }
        super::TargetPredicate::SpellColors(colors) => {
            encode_color_predicate(encoder, 13, colors)?;
        }
        super::TargetPredicate::SpellTargetingSource => encoder.u8(32),
        super::TargetPredicate::SpellOrPermanent => encoder.u8(8),
        super::TargetPredicate::SpellOrPermanentColors(colors) => {
            encode_color_predicate(encoder, 14, colors)?;
        }
        super::TargetPredicate::SpellOrPermanentColorsConditional(colors) => {
            encode_color_predicate(encoder, 48, colors)?;
        }
        super::TargetPredicate::SpellOrCreatureColors(colors) => {
            encode_color_predicate(encoder, 49, colors)?;
        }
        super::TargetPredicate::SourceControllerGraveyardCreatureWithMutate => encoder.u8(250),
        super::TargetPredicate::SourceControllerZoneCards { zone, card_types } =>
            target_gift::encode_zone_cards(encoder, *zone, card_types)?,
        super::TargetPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => {
            encoder.u8(33);
            encoder.u8(ability_zone_tag(*zone));
            encode_ids(encoder, card_types)?;
            encode_mana_colors(encoder, colors)?;
        }
        super::TargetPredicate::TargetPlayerZoneCards {
            zone,
            card_types,
            player_target_group,
        } => {
            encoder.u8(27);
            encoder.u8(ability_zone_tag(*zone));
            encode_ids(encoder, card_types)?;
            encoder.u16(*player_target_group);
        }
        super::TargetPredicate::SourceControllerLibraryCardWithSourceManaValue => encoder.u8(79),
        super::TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => encoder.u8(108),
        super::TargetPredicate::CreatureWithAttachedAura => encoder.u8(84),
        predicate @ (super::TargetPredicate::ZoneCards { .. }
        | super::TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | super::TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | super::TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | super::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }) => zone_characteristics::encode(encoder, predicate)?,
        super::TargetPredicate::AnteCard => encoder.u8(18),
    }
    Ok(())
}
fn encode_color_predicate(
    encoder: &mut Encoder,
    tag: u8,
    colors: &[crate::ManaColor],
) -> Result<(), ArtifactError> {
    encoder.u8(tag);
    encode_mana_colors(encoder, colors)
}
fn encode_permanent_characteristics(
    encoder: &mut Encoder,
    predicate: &super::TargetPredicate,
) -> Result<(), ArtifactError> {
    let super::TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = predicate
    else {
        unreachable!("called only for permanent-characteristics targets");
    };
    let required_supertype_extended = !required_supertypes.is_empty();
    let excluded_supertype_extended =
        required_supertype_extended || !excluded_supertypes.is_empty();
    let extended =
        excluded_supertype_extended || !required_colors.is_empty() || !excluded_keywords.is_empty();
    encoder.u8(if required_supertype_extended {
        60
    } else if excluded_supertype_extended {
        43
    } else if extended {
        42
    } else {
        16
    });
    encode_ids(encoder, required_types)?;
    if required_supertype_extended {
        encode_ids(encoder, required_supertypes)?;
    }
    encode_ids(encoder, required_subtypes)?;
    encode_ids(encoder, required_keywords)?;
    if extended {
        encode_mana_colors(encoder, required_colors)?;
    }
    encode_ids(encoder, excluded_types)?;
    encode_mana_colors(encoder, excluded_colors)?;
    encode_ids(encoder, excluded_subtypes)?;
    if extended {
        encode_ids(encoder, excluded_keywords)?;
    }
    if excluded_supertype_extended {
        encode_ids(encoder, excluded_supertypes)?;
    }
    super::target_controller::encode(encoder, *controller);
    encoder.u8(match owner {
        crate::TargetOwnerRelation::Any => 1,
        crate::TargetOwnerRelation::SourceController => 2,
        crate::TargetOwnerRelation::OpponentOfSourceController => 3,
    });
    encoder.bool(*nontoken);
    encoder.bool(attacking.is_some());
    if let Some(attacking) = attacking {
        encoder.bool(*attacking);
    }
    encoder.bool(*exclude_source);
    encode_target_comparisons(encoder, comparisons)
}
fn encode_target_comparisons(
    encoder: &mut Encoder,
    comparisons: &[crate::TargetCharacteristicComparison],
) -> Result<(), ArtifactError> {
    encoder.len(comparisons.len())?;
    for comparison in comparisons {
        encoder.u8(match comparison.target {
            crate::TargetCharacteristic::Power => 1,
            crate::TargetCharacteristic::Toughness => 2,
        });
        encoder.u8(match comparison.comparison {
            crate::TargetComparison::LessThan => 1,
            crate::TargetComparison::LessThanOrEqual => 2,
            crate::TargetComparison::Equal => 3,
            crate::TargetComparison::GreaterThanOrEqual => 4,
        });
        encoder.u8(match comparison.source {
            crate::TargetCharacteristic::Power => 1,
            crate::TargetCharacteristic::Toughness => 2,
        });
    }
    Ok(())
}
pub(super) fn decode_target_predicate(
    decoder: &mut Decoder<'_>,
) -> Result<super::TargetPredicate, ArtifactError> {
    let tag = decoder.u8()?;
    if tag == 104 {
        let [count] = <[_; 1]>::try_from(decode_target_inputs(decoder)?)
            .map_err(|_| ArtifactError::InvalidReference)?;
        if !matches!(
            count,
            crate::TargetPredicateInput::ChosenX
                | crate::TargetPredicateInput::Counted { .. }
                | crate::TargetPredicateInput::SourceTimesKicked
                | crate::TargetPredicateInput::ScaledX { .. }
                | crate::TargetPredicateInput::EventAmount
        ) {
            return Err(ArtifactError::InvalidReference);
        }
        let tag = decoder.u8()?;
        return Ok(super::TargetPredicate::UpToCount {
            count,
            inner: Box::new(decode_group_predicate(decoder, tag, MAXIMUM_RELATIONS)?),
        });
    }
    decode_group_predicate(decoder, tag, MAXIMUM_RELATIONS)
}

/// The most relations that wrap the predicate of one group.
const MAXIMUM_RELATIONS: u8 = 4;

fn decode_group_predicate(
    decoder: &mut Decoder<'_>,
    tag: u8,
    left: u8,
) -> Result<super::TargetPredicate, ArtifactError> {
    if !matches!(tag, 89 | 103 | 105) {
        return decode_target_predicate_leaf(decoder, tag);
    }
    let Some(left) = left.checked_sub(1) else {
        return Err(ArtifactError::InvalidReference);
    };
    let relation = if tag == 105 {
        Some(decode_target_relation(decoder)?)
    } else {
        None
    };
    let next = decoder.u8()?;
    let inner = Box::new(decode_group_predicate(decoder, next, left)?);
    Ok(match relation {
        Some(relation) => super::TargetPredicate::Related { relation, inner },
        None if tag == 103 => super::TargetPredicate::SameOwner(inner),
        None => super::TargetPredicate::SameController(inner),
    })
}

fn encode_target_relation(
    encoder: &mut Encoder,
    relation: &crate::TargetRelation<crate::TargetPredicateInput>,
) -> Result<(), ArtifactError> {
    use crate::TargetRelation as Relation;
    encoder.u8(relation.tag());
    match relation {
        Relation::TotalAtMost { property, limit } => {
            encoder.u8(property.tag());
            match limit {
                crate::TargetLimit::Constant(limit) => {
                    encoder.u8(1);
                    encoder.u32(limit.cast_unsigned());
                }
                crate::TargetLimit::Input(input) => {
                    encoder.u8(2);
                    encode_target_inputs(encoder, std::slice::from_ref(input))?;
                }
            }
        }
        Relation::OtherThanTargets { target_group }
        | Relation::ControlledByTargetPlayer { target_group }
        | Relation::SharesTypeWithTargets { target_group, .. }
        | Relation::AttachedToTargets { target_group } => {
            encoder.u32(u32::from(*target_group));
            if let Relation::SharesTypeWithTargets { listed, .. } = relation
                && *listed != 0
            {
                encoder.u8(*listed);
            }
        }
        Relation::AtMostTargets {
            target_group,
            number,
        } => {
            encoder.u32(u32::from(*target_group));
            encoder.u8(number.tag());
        }
        Relation::ExactCount(input) => {
            encode_target_inputs(encoder, std::slice::from_ref(input))?;
        }
        Relation::DifferentNames
        | Relation::DifferentControllers
        | Relation::DifferentOwners
        | Relation::DifferentManaValues
        | Relation::DifferentPowers
        | Relation::SharedCardType
        | Relation::SharedCreatureType
        | Relation::OneOfEachCardType
        | Relation::OneOfEachColor
        | Relation::AdditionalPerKick
        | Relation::AtAnnouncement => {}
    }
    Ok(())
}

fn decode_target_relation(
    decoder: &mut Decoder<'_>,
) -> Result<crate::TargetRelation<crate::TargetPredicateInput>, ArtifactError> {
    use crate::TargetRelation as Relation;
    let tag = decoder.u8()?;
    if let Some(relation) = Relation::plain(tag) {
        return Ok(relation);
    }
    match tag {
        9 => {
            let tag = decoder.u8()?;
            let property =
                crate::TargetTotal::from_tag(tag).ok_or_else(|| unknown("target_total", tag))?;
            let limit = match decoder.u8()? {
                1 => crate::TargetLimit::Constant(decoder.u32()?.cast_signed()),
                2 => {
                    let [input] = <[_; 1]>::try_from(decode_target_inputs(decoder)?)
                        .map_err(|_| ArtifactError::InvalidReference)?;
                    crate::TargetLimit::Input(input)
                }
                tag => return Err(unknown("target_limit", tag)),
            };
            Ok(Relation::TotalAtMost { property, limit })
        }
        10 => Ok(Relation::OtherThanTargets {
            target_group: u16::try_from(decoder.u32()?)
                .map_err(|_| ArtifactError::InvalidReference)?,
        }),
        11 => {
            let [input] = <[_; 1]>::try_from(decode_target_inputs(decoder)?)
                .map_err(|_| ArtifactError::InvalidReference)?;
            Ok(Relation::ExactCount(input))
        }
        12 => Ok(Relation::ControlledByTargetPlayer {
            target_group: u16::try_from(decoder.u32()?)
                .map_err(|_| ArtifactError::InvalidReference)?,
        }),
        13 | 14 => Ok(Relation::SharesTypeWithTargets {
            target_group: u16::try_from(decoder.u32()?)
                .map_err(|_| ArtifactError::InvalidReference)?,
            permanent: tag == 14,
            listed: 0,
        }),
        35 => Ok(Relation::SharesTypeWithTargets {
            target_group: u16::try_from(decoder.u32()?)
                .map_err(|_| ArtifactError::InvalidReference)?,
            permanent: false,
            listed: match decoder.u8()? {
                listed @ 1..32 => listed,
                listed => return Err(unknown("target_relation_types", listed)),
            },
        }),
        15 => Ok(Relation::AttachedToTargets {
            target_group: u16::try_from(decoder.u32()?)
                .map_err(|_| ArtifactError::InvalidReference)?,
        }),
        55 => {
            let target_group =
                u16::try_from(decoder.u32()?).map_err(|_| ArtifactError::InvalidReference)?;
            let tag = decoder.u8()?;
            Ok(Relation::AtMostTargets {
                target_group,
                number: crate::TargetTotal::from_tag(tag)
                    .ok_or_else(|| unknown("target_total", tag))?,
            })
        }
        tag => Err(unknown("target_relation", tag)),
    }
}

fn decode_target_predicate_leaf(
    decoder: &mut Decoder<'_>,
    tag: u8,
) -> Result<super::TargetPredicate, ArtifactError> {
    Ok(match tag {
        80 => super::TargetPredicate::ActivatedOrTriggeredAbility,
        target_stack::TAG => target_stack::decode(decoder)?,
        1 => super::TargetPredicate::Any,
        2 => super::TargetPredicate::Player,
        70 => super::TargetPredicate::CreatureOrPlaneswalker,
        54 => super::TargetPredicate::PlayerOrPlaneswalker,
        57 => super::TargetPredicate::PlayerAttackedThisTurn,
        109 => super::TargetPredicate::PlayerHolding {
            program: decode_id(decoder)?,
        },
        20 => super::TargetPredicate::OpponentPlayer,
        38 => super::TargetPredicate::OpponentPlayerOrPlaneswalker,
        4 => super::TargetPredicate::Spell,
        31 => super::TargetPredicate::SpellWithSingleTarget,
        51 => super::TargetPredicate::SpellNoncreature,
        55 => super::TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue,
        5 => super::TargetPredicate::Permanent,
        85 => super::TargetPredicate::NonCommanderCreature,
        64 => super::TargetPredicate::PermanentNotEnchanted,
        83 => super::TargetPredicate::FaceDownCreature,
        87 => super::TargetPredicate::Historic,
        73 => super::TargetPredicate::PermanentTypesOtherThanAttachedObject(decode_ids(decoder)?),
        6 => super::TargetPredicate::PermanentTypes(decode_ids(decoder)?),
        65 => super::TargetPredicate::SnowLand,
        34 => super::TargetPredicate::ActivatedAbilityFromSourceTypes(decode_ids(decoder)?),
        74 => super::TargetPredicate::OpponentPermanentTypes(decode_ids(decoder)?),
        77 => super::TargetPredicate::TeamworkConditionalManaValue {
            types: decode_ids(decoder)?,
            maximum: decoder.i64()?,
        },
        72 => super::TargetPredicate::GiftConditionalSpellTypes(decode_ids(decoder)?),
        25 => super::TargetPredicate::SpellTypes(decode_ids(decoder)?),
        82 => super::TargetPredicate::SpellSubtypes(decode_ids(decoder)?),
        61 => super::TargetPredicate::SpellTargetingSourceControllerPermanent {
            card_types: decode_ids(decoder)?,
            subtypes: decode_ids(decoder)?,
        },
        62 => super::TargetPredicate::PermanentTypesMatchingTarget {
            target_group: decoder.u16()?,
            matching_types: decode_ids(decoder)?,
        },
        69 => super::TargetPredicate::CreatureWithoutSharedTypesWithTarget {
            target_group: decoder.u16()?,
        },
        91 => super::TargetPredicate::PermanentOtherThanTarget {
            target_group: decoder.u16()?,
        },
        92 => super::TargetPredicate::PermanentTypesOtherThanTarget {
            target_group: decoder.u16()?,
            card_types: decode_ids(decoder)?,
        },
        30 | 90 => target_predicate::decode_spell_characteristics(decoder, tag == 90)?,
        59 => super::TargetPredicate::AttackingOrBlockingCreature,
        66 => super::TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types: decode_ids(decoder)?,
            aura_subtype: decoder
                .bool()?
                .then(|| decoder.u32().map(crate::SubtypeId::from_index))
                .transpose()?,
        },
        7 => super::TargetPredicate::BlockingCreature,
        52 => super::TargetPredicate::BlockingCreatureControlledBy(
            super::target_controller::decode(decoder)?,
        ),
        36 => super::TargetPredicate::BlockedAttackingCreature,
        40 => super::TargetPredicate::CreatureBlockedBySource,
        67 => super::TargetPredicate::CreatureBlockingOrBlockedBySource,
        58 => super::TargetPredicate::CreatureDealtDamageThisTurn,
        93 => super::TargetPredicate::PermanentEnteredThisTurn {
            card_types: decode_ids(decoder)?,
            tokens_only: decoder.bool()?,
        },
        19 => super::TargetPredicate::DefendingPlayerCreature,
        39 => super::TargetPredicate::AttackingSourceControllerCreature {
            excluded_keywords: decode_ids(decoder)?,
        },
        47 => super::TargetPredicate::DefendingPlayerPermanentTypes(decode_ids(decoder)?),
        10 => super::TargetPredicate::TappedCreature,
        50 => super::TargetPredicate::TappedCreatureControlledBy(super::target_controller::decode(
            decoder,
        )?),
        63 => super::TargetPredicate::UntappedCreatureControlledBy(
            super::target_controller::decode(decoder)?,
        ),
        21 => super::TargetPredicate::CreaturePowerAtMost(decoder.i64()?),
        45 => super::TargetPredicate::CreaturePowerToughness {
            power: decoder.i64()?,
            toughness: decoder.i64()?,
        },
        44 => super::TargetPredicate::CreatureToughnessAtMost {
            maximum: decoder.i64()?,
            controller: super::target_controller::decode(decoder)?,
        },
        11 => super::TargetPredicate::PermanentColors(decode_mana_colors(decoder)?),
        35 => super::TargetPredicate::PermanentTypeColors {
            card_types: decode_ids(decoder)?,
            colors: decode_mana_colors(decoder)?,
        },
        12 => super::TargetPredicate::PermanentSubtypes(decode_ids(decoder)?),
        94..=97 | 100..=102 | 106 | 107 | 111 | 141 | 171 => {
            super::TargetPredicate::ObjectMatching {
                domain: crate::TargetObjectDomain::from_predicate_tag(tag)
                    .ok_or_else(|| unknown("target_predicate", tag))?,
                predicate: vizier_content_codec::decode_predicate(decoder)?,
                inputs: decode_target_inputs(decoder)?,
            }
        }
        110 => super::TargetPredicate::KindsMatching {
            kinds: decode_target_kinds(decoder)?,
            inputs: decode_target_inputs(decoder)?,
        },
        68 => super::TargetPredicate::PermanentTypesOrSubtypes {
            card_types: decode_ids(decoder)?,
            subtypes: decode_ids(decoder)?,
        },
        15 => super::TargetPredicate::PermanentWithoutSubtypes(decode_ids(decoder)?),
        22 => super::TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(decode_ids(
            decoder,
        )?),
        16 => decode_permanent_characteristics(decoder, false, false, false)?,
        42 => decode_permanent_characteristics(decoder, true, false, false)?,
        43 => decode_permanent_characteristics(decoder, true, false, true)?,
        60 => decode_permanent_characteristics(decoder, true, true, true)?,
        41 => super::TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep,
        37 => super::TargetPredicate::PermanentWithoutKeyword {
            required_types: decode_ids(decoder)?,
            keyword: crate::KeywordAbilityId::from_index(decoder.u32()?),
        },
        24 => super::TargetPredicate::SourceControllerPermanentTypes(decode_ids(decoder)?),
        29 => target_predicate::decode_attached_to_types(decoder)?,
        53 => target_predicate::decode_attached_to_types_by_controller(decoder)?,
        17 => super::TargetPredicate::ObjectNumericComparison(crate::TargetNumericComparison {
            role: crate::TargetObjectRole::Spell,
            required_types: Vec::new(),
            value: crate::TargetNumericValue::ManaValue,
            comparison: crate::TargetComparison::Equal,
            operand: decode_number(decoder, 0)?,
        }),
        28 => super::TargetPredicate::ObjectNumericComparison(crate::TargetNumericComparison {
            role: match decoder.u8()? {
                1 => crate::TargetObjectRole::Spell,
                2 => crate::TargetObjectRole::Permanent,
                value => return Err(unknown("target object role", value)),
            },
            required_types: decode_ids(decoder)?,
            value: match decoder.u8()? {
                1 => crate::TargetNumericValue::ManaValue,
                2 => crate::TargetNumericValue::Power,
                4 => crate::TargetNumericValue::Toughness,
                3 => crate::TargetNumericValue::Counter(super::decode_counter_kind(decoder.u8()?)?),
                value => return Err(unknown("target numeric value", value)),
            },
            comparison: match decoder.u8()? {
                1 => crate::TargetComparison::LessThan,
                2 => crate::TargetComparison::LessThanOrEqual,
                3 => crate::TargetComparison::Equal,
                4 => crate::TargetComparison::GreaterThanOrEqual,
                value => return Err(unknown("target comparison", value)),
            },
            operand: decode_number(decoder, 0)?,
        }),
        13 => super::TargetPredicate::SpellColors(decode_mana_colors(decoder)?),
        32 => super::TargetPredicate::SpellTargetingSource,
        8 => super::TargetPredicate::SpellOrPermanent,
        14 => super::TargetPredicate::SpellOrPermanentColors(decode_mana_colors(decoder)?),
        48 => {
            super::TargetPredicate::SpellOrPermanentColorsConditional(decode_mana_colors(decoder)?)
        }
        49 => super::TargetPredicate::SpellOrCreatureColors(decode_mana_colors(decoder)?),
        250 => super::TargetPredicate::SourceControllerGraveyardCreatureWithMutate,
        9 => super::TargetPredicate::SourceControllerZoneCards {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
        },
        33 => super::TargetPredicate::SourceControllerZoneCardsWithColors {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            colors: decode_mana_colors(decoder)?,
        },
        26 => super::TargetPredicate::ZoneCards {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
        },
        46 => super::TargetPredicate::ZoneCards {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            required_supertypes: Vec::new(),
            required_subtypes: decode_ids(decoder)?,
        },
        56 => super::TargetPredicate::ZoneCards {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            required_supertypes: decode_ids(decoder)?,
            required_subtypes: decode_ids(decoder)?,
        },
        27 => super::TargetPredicate::TargetPlayerZoneCards {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            player_target_group: decoder.u16()?,
        },
        75 => zone_characteristics::decode_types(decoder)?,
        76 => zone_characteristics::decode_any_subtype(decoder)?,
        88 => zone_characteristics::decode_any_zone_subtype(decoder)?,
        79 => super::TargetPredicate::SourceControllerLibraryCardWithSourceManaValue,
        108 => super::TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue,
        84 => super::TargetPredicate::CreatureWithAttachedAura,
        81 => zone_characteristics::decode_types_and_subtypes(decoder)?,
        71 => zone_characteristics::decode(decoder)?,
        78 => super::TargetPredicate::CapturedCombatDamageGraveyardSpell,
        86 => super::TargetPredicate::CapturedDamageRecipientCreature,
        18 => super::TargetPredicate::AnteCard,
        tag => return Err(unknown("target_predicate", tag)),
    })
}
fn decode_target_kinds(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<(crate::TargetObjectDomain, vizier_rules::ObjectPredicate)>, ArtifactError> {
    let count = decoder.u8()?;
    (0..count)
        .map(|_| {
            let tag = decoder.u8()?;
            Ok((
                crate::TargetObjectDomain::from_predicate_tag(tag)
                    .ok_or_else(|| unknown("target_predicate_domain", tag))?,
                vizier_content_codec::decode_predicate(decoder)?,
            ))
        })
        .collect()
}
fn decode_permanent_characteristics(
    decoder: &mut Decoder<'_>,
    extended: bool,
    required_supertype_extended: bool,
    excluded_supertype_extended: bool,
) -> Result<super::TargetPredicate, ArtifactError> {
    let required_types = decode_ids(decoder)?;
    let required_supertypes = if required_supertype_extended {
        decode_ids(decoder)?
    } else {
        Vec::new()
    };
    let required_subtypes = decode_ids(decoder)?;
    let required_keywords = decode_ids(decoder)?;
    let required_colors = if extended {
        decode_mana_colors(decoder)?
    } else {
        Vec::new()
    };
    let excluded_types = decode_ids(decoder)?;
    let excluded_colors = decode_mana_colors(decoder)?;
    let excluded_subtypes = decode_ids(decoder)?;
    let excluded_keywords = if extended {
        decode_ids(decoder)?
    } else {
        Vec::new()
    };
    let excluded_supertypes = if excluded_supertype_extended {
        decode_ids(decoder)?
    } else {
        Vec::new()
    };
    let controller = super::target_controller::decode(decoder)?;
    let owner = match decoder.u8()? {
        1 => crate::TargetOwnerRelation::Any,
        2 => crate::TargetOwnerRelation::SourceController,
        3 => crate::TargetOwnerRelation::OpponentOfSourceController,
        value => return Err(unknown("target owner relation", value)),
    };
    let nontoken = decoder.bool()?;
    let attacking = decoder.bool()?.then(|| decoder.bool()).transpose()?;
    let exclude_source = decoder.bool()?;
    let comparisons = decoder.vec(|decoder| {
        Ok(crate::TargetCharacteristicComparison {
            target: decode_target_characteristic(decoder.u8()?)?,
            comparison: match decoder.u8()? {
                1 => crate::TargetComparison::LessThan,
                2 => crate::TargetComparison::LessThanOrEqual,
                3 => crate::TargetComparison::Equal,
                4 => crate::TargetComparison::GreaterThanOrEqual,
                value => return Err(unknown("target comparison", value)),
            },
            source: decode_target_characteristic(decoder.u8()?)?,
        })
    })?;
    Ok(super::TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    })
}
fn decode_target_characteristic(value: u8) -> Result<crate::TargetCharacteristic, ArtifactError> {
    match value {
        1 => Ok(crate::TargetCharacteristic::Power),
        2 => Ok(crate::TargetCharacteristic::Toughness),
        value => Err(unknown("target characteristic", value)),
    }
}
pub(super) fn encode_ability_traits(
    encoder: &mut Encoder,
    traits: &BTreeSet<AbilityTrait>,
) -> Result<(), ArtifactError> {
    encoder.len(traits.len())?;
    for value in traits {
        encoder.u8(ability_trait_tag(*value));
        if let AbilityTrait::LevelRange { minimum, maximum } = value {
            encoder.u32(*minimum);
            encoder.option(maximum.as_ref(), |encoder, maximum| {
                encoder.u32(*maximum);
                Ok(())
            })?;
        }
        if let AbilityTrait::ClassLevel(level) = value {
            encoder.u32(*level);
        }
        if let AbilityTrait::TriggerTimesEachTurn(uses) = value {
            encoder.u32(*uses);
        }
    }
    Ok(())
}
pub(super) fn decode_ability_traits(
    decoder: &mut Decoder<'_>,
) -> Result<BTreeSet<AbilityTrait>, ArtifactError> {
    let values = decoder.vec(|decoder| {
        let value = decode_ability_trait(decoder.u8()?)?;
        Ok(if matches!(value, AbilityTrait::LevelRange { .. }) {
            let minimum = decoder.u32()?;
            let maximum = decoder.option(Decoder::u32)?;
            if maximum.is_some_and(|maximum| maximum < minimum) {
                return Err(ArtifactError::InvalidReference);
            }
            AbilityTrait::LevelRange { minimum, maximum }
        } else if matches!(value, AbilityTrait::ClassLevel(_)) {
            AbilityTrait::ClassLevel(decoder.u32()?)
        } else if matches!(value, AbilityTrait::TriggerTimesEachTurn(_)) {
            let uses = decoder.u32()?;
            if uses < 2 {
                return Err(ArtifactError::InvalidReference);
            }
            AbilityTrait::TriggerTimesEachTurn(uses)
        } else {
            value
        })
    })?;
    let result: BTreeSet<_> = values.iter().copied().collect();
    if result.len() != values.len() {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(result)
}

pub(super) fn encode_link(encoder: &mut Encoder, link: AbilityLink) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encoder.u32(link.group);
    match link.role {
        AbilityLinkRole::Exiler => encoder.u8(1),
        AbilityLinkRole::LinkedReference => encoder.u8(2),
        AbilityLinkRole::Imprint => encoder.u8(3),
        AbilityLinkRole::Pair => encoder.u8(4),
        AbilityLinkRole::Custom(value) => {
            encoder.u8(5);
            encoder.u16(value);
        }
    }
    Ok(())
}
pub(super) fn decode_link(decoder: &mut Decoder<'_>) -> Result<AbilityLink, ArtifactError> {
    let group = decoder.u32()?;
    let role = match decoder.u8()? {
        1 => AbilityLinkRole::Exiler,
        2 => AbilityLinkRole::LinkedReference,
        3 => AbilityLinkRole::Imprint,
        4 => AbilityLinkRole::Pair,
        5 => AbilityLinkRole::Custom(decoder.u16()?),
        tag => return Err(unknown("ability_link_role", tag)),
    };
    Ok(AbilityLink { group, role })
}

pub(super) fn encode_option_colors(
    encoder: &mut Encoder,
    colors: Option<ColorSet>,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encoder.bool(colors.is_some());
    if let Some(colors) = colors {
        encoder.u8(colors.bits());
    }
    Ok(())
}
pub(super) fn encode_option_mana_kinds(
    encoder: &mut Encoder,
    values: Option<&[ManaKind]>,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encoder.bool(values.is_some());
    if let Some(values) = values {
        encoder.len(values.len())?;
        for value in values {
            encoder.u8(mana_kind_tag(*value));
        }
    }
    Ok(())
}
pub(super) fn decode_option_mana_kinds(
    decoder: &mut Decoder<'_>,
) -> Result<Option<Vec<ManaKind>>, ArtifactError> {
    decoder.option(|decoder| decoder.vec(|decoder| decode_mana_kind(decoder.u8()?)))
}
pub(super) fn encode_strings(
    encoder: &mut Encoder,
    values: &[String],
) -> Result<(), ArtifactError> {
    encode_vec(encoder, values, |encoder, value| encoder.string(value))
}
pub(super) fn encode_option_string(
    encoder: &mut Encoder,
    value: Option<&str>,
) -> Result<(), ArtifactError> {
    encoder.bool(value.is_some());
    if let Some(value) = value {
        encoder.string(value)?;
    }
    Ok(())
}

pub(super) fn encode_id<K>(encoder: &mut Encoder, id: DenseId<K>) {
    encoder.u32(id.index());
}

pub(super) fn decode_id<K>(decoder: &mut Decoder<'_>) -> Result<DenseId<K>, ArtifactError> {
    Ok(DenseId::from_index(decoder.u32()?))
}

pub(super) fn encode_ids<K>(
    encoder: &mut Encoder,
    values: &[DenseId<K>],
) -> Result<(), ArtifactError> {
    encoder.len(values.len())?;
    for value in values {
        encode_id(encoder, *value);
    }
    Ok(())
}

pub(super) fn decode_ids<K>(decoder: &mut Decoder<'_>) -> Result<Vec<DenseId<K>>, ArtifactError> {
    decoder.vec(decode_id)
}
include!("catalog_optional_id_values.rs");
include!("catalog_resolution_selection_values.rs");
include!("catalog_simple_values.rs");

fn encode_integer_predicate(encoder: &mut Encoder, tag: u8, value: i64) {
    encoder.u8(tag);
    encoder.i64(value);
}

#[cfg(test)]
#[path = "catalog_type_line_tests.rs"]
mod type_line_tests;

#[cfg(test)]
mod controller_count_event_input_tests {
    use super::*;
    use vizier_rules::ObjectNumber;

    #[test]
    fn candidate_graveyard_input_round_trip_rejects_unknown_tag() {
        let input = crate::TargetPredicateInput::ControllerGraveyardSize;
        let mut encoder = Encoder::default();
        encode_target_inputs(&mut encoder, std::slice::from_ref(&input)).unwrap();
        let mut bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_target_inputs(&mut decoder).unwrap(), vec![input]);
        decoder.finish().unwrap();
        assert_eq!(bytes.last(), Some(&15));
        *bytes.last_mut().unwrap() = 255;
        assert!(decode_target_inputs(&mut Decoder::new(&bytes).unwrap()).is_err());
    }

    #[test]
    fn event_input_refuses_controller_counts_and_unknown_numbers() {
        for number in [
            ObjectNumber::Power,
            ObjectNumber::Toughness,
            ObjectNumber::ManaValue,
            ObjectNumber::ColorCount,
            ObjectNumber::PowerPlusToughness,
            ObjectNumber::BasePower,
            ObjectNumber::BaseToughness,
            ObjectNumber::CommandZoneCasts,
            ObjectNumber::ToxicValue,
        ] {
            let input = crate::TargetPredicateInput::EventObject(number);
            let mut encoder = Encoder::default();
            encode_target_inputs(&mut encoder, std::slice::from_ref(&input)).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode_target_inputs(&mut decoder).unwrap(), vec![input]);
            decoder.finish().unwrap();
            for tag in [111, 112, 255] {
                let mut invalid = bytes.clone();
                *invalid.last_mut().unwrap() = tag;
                assert!(decode_target_inputs(&mut Decoder::new(&invalid).unwrap()).is_err());
            }
        }
        {
            let number = ObjectNumber::ControllerGraveyardCardCount;
            let mut encoder = Encoder::default();
            assert!(
                encode_target_inputs(
                    &mut encoder,
                    &[crate::TargetPredicateInput::EventObject(number)]
                )
                .is_err()
            );
        }
    }
}
