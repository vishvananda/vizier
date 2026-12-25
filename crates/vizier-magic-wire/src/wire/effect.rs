use vizier_core::{CheckedI64, EventSeq};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, bounded, decode_ability_definition_id, decode_duration, decode_effect_dependency_id,
    decode_effect_kind_id, decode_entity, decode_game_id, decode_player, decode_predicate_id,
    decode_program_id, decode_reference, decode_replacement_class_id, decode_rule_tag,
    decode_selector_id, decode_source, decode_typed, encode_ability_definition_id, encode_duration,
    encode_effect_dependency_id, encode_effect_kind_id, encode_entity, encode_game_id,
    encode_player, encode_predicate_id, encode_program_id, encode_reference,
    encode_replacement_class_id, encode_rule_tag, encode_selector_id, encode_source, encode_typed,
    required,
};
use crate::state::{
    AffectedSetPolicy, ContinuousEffect, ContinuousLayer, DelayedTriggerEffect, EffectKind,
    EffectState, LayerPart, PartAffectedSet, PowerToughnessLayer, PreventionEffect,
    ReplacementEffect, RuleQueryEffect, RuleQueryKind, ScheduledEffect, SourceSnapshotPolicy,
    Timestamp,
};

pub(crate) fn encode_effect(value: &EffectState) -> wire::EffectState {
    encode_effect_with(value, encode_typed)
}

pub(crate) fn encode_effect_with<V>(
    value: &EffectState<
        crate::state::EffectId,
        crate::state::GameInstanceId,
        crate::state::FlowId,
        crate::state::RulesSource,
        Timestamp,
        crate::state::Duration,
        EffectKind,
        V,
    >,
    capture: impl Fn(&V) -> wire::TypedValue,
) -> wire::EffectState {
    let EffectState {
        id,
        game,
        flow,
        source,
        controller,
        created_at,
        duration,
        program,
        kind,
        captured,
    } = value;
    wire::EffectState {
        id: Some(encode_entity(*id)),
        game: Some(encode_game_id(*game)),
        flow: flow.map(encode_entity),
        source: Some(encode_source(source)),
        controller: controller.map(encode_player),
        created_at: created_at.0,
        duration: Some(encode_duration(duration)),
        kind: Some(encode_effect_kind(kind, captured.len())),
        captured: captured.iter().map(capture).collect(),
        program: Some(encode_program_id(*program)),
    }
}

pub(crate) fn decode_effect(value: wire::EffectState) -> Result<EffectState, WireError> {
    decode_effect_with(value, decode_typed)
}

type CapturedEffect<V> = EffectState<
    crate::state::EffectId,
    crate::state::GameInstanceId,
    crate::state::FlowId,
    crate::state::RulesSource,
    Timestamp,
    crate::state::Duration,
    EffectKind,
    V,
>;

pub(crate) fn decode_effect_with<V>(
    value: wire::EffectState,
    capture: impl Fn(wire::TypedValue) -> Result<V, WireError>,
) -> Result<CapturedEffect<V>, WireError> {
    bounded(value.captured.len(), "effect.captured")?;
    Ok(EffectState {
        id: decode_entity(required(value.id, "effect.id")?)?,
        game: decode_game_id(value.game, "effect.game")?,
        flow: value.flow.map(decode_entity).transpose()?,
        source: decode_source(required(value.source, "effect.source")?)?,
        controller: value.controller.map(decode_player),
        created_at: Timestamp(value.created_at),
        duration: decode_duration(required(value.duration, "effect.duration")?)?,
        program: decode_program_id(value.program, "effect.program")?,
        kind: decode_effect_kind(required(value.kind, "effect.kind")?, value.captured.len())?,
        captured: value
            .captured
            .into_iter()
            .map(capture)
            .collect::<Result<_, _>>()?,
    })
}

fn encode_effect_kind(value: &EffectKind, capture_count: usize) -> wire::EffectKind {
    use wire::effect_kind::Kind;
    wire::EffectKind {
        kind: Some(match value {
            EffectKind::Continuous(value) => {
                Kind::Continuous(encode_continuous(value, capture_count))
            }
            EffectKind::Replacement(value) => Kind::Replacement(encode_replacement(value)),
            EffectKind::Prevention(value) => Kind::Prevention(encode_prevention(value)),
            EffectKind::Query(value) => Kind::Query(encode_query(value)),
            EffectKind::DelayedTrigger(value) => {
                Kind::DelayedTrigger(encode_delayed_trigger(*value))
            }
            EffectKind::Scheduled(value) => Kind::Scheduled(encode_scheduled(value)),
        }),
    }
}

fn decode_effect_kind(
    value: wire::EffectKind,
    capture_count: usize,
) -> Result<EffectKind, WireError> {
    use wire::effect_kind::Kind;
    match required(value.kind, "effect_kind.kind")? {
        Kind::Continuous(value) => {
            decode_continuous(value, capture_count).map(EffectKind::Continuous)
        }
        Kind::Replacement(value) => decode_replacement(value).map(EffectKind::Replacement),
        Kind::Prevention(value) => decode_prevention(value).map(EffectKind::Prevention),
        Kind::Query(value) => decode_query(value).map(EffectKind::Query),
        Kind::DelayedTrigger(value) => {
            decode_delayed_trigger(value).map(EffectKind::DelayedTrigger)
        }
        Kind::Scheduled(value) => decode_scheduled(value).map(EffectKind::Scheduled),
    }
}

fn encode_continuous(value: &ContinuousEffect, capture_count: usize) -> wire::ContinuousEffect {
    let ContinuousEffect {
        affected,
        duration_conditions,
        parts,
    } = value;
    wire::ContinuousEffect {
        affected: Some(encode_affected(affected)),
        parts: parts
            .iter()
            .map(|part| encode_layer_part(part, capture_count))
            .collect(),
        duration_conditions: duration_conditions
            .iter()
            .copied()
            .map(encode_duration_condition)
            .collect(),
    }
}

fn decode_continuous(
    value: wire::ContinuousEffect,
    capture_count: usize,
) -> Result<ContinuousEffect, WireError> {
    bounded(value.parts.len(), "continuous.parts")?;
    bounded(
        value.duration_conditions.len(),
        "continuous.duration_conditions",
    )?;
    Ok(ContinuousEffect {
        affected: decode_affected(required(value.affected, "continuous.affected")?)?,
        duration_conditions: value
            .duration_conditions
            .into_iter()
            .map(decode_duration_condition)
            .collect::<Result<_, _>>()?,
        parts: value
            .parts
            .into_iter()
            .map(|part| decode_layer_part(part, capture_count))
            .collect::<Result<_, _>>()?,
    })
}

pub(crate) fn encode_duration_condition(
    value: vizier_rules::DurationCondition,
) -> wire::DurationCondition {
    use wire::duration_condition::Kind;
    let kind = match value {
        vizier_rules::DurationCondition::ObjectIsTapped { object } => {
            Kind::ObjectIsTapped(encode_duration_object(object))
        }
        vizier_rules::DurationCondition::ObjectControlledBy { object, player } => {
            Kind::ObjectControlledBy(wire::DurationControllerCondition {
                object: encode_duration_object(object),
                player: match player {
                    vizier_rules::DurationPlayer::EffectController => {
                        wire::DurationPlayer::EffectController as i32
                    }
                    vizier_rules::DurationPlayer::PermittedPlayer => {
                        wire::DurationPlayer::PermittedPlayer as i32
                    }
                },
            })
        }
        vizier_rules::DurationCondition::ObjectHasCounter { object, counter } => {
            Kind::ObjectHasCounter(wire::DurationCounterCondition {
                object: encode_duration_object(object),
                counter: u32::from(counter.tag()),
            })
        }
        vizier_rules::DurationCondition::ObjectInState { object, fact } => {
            Kind::ObjectInState(wire::DurationStateCondition {
                object: encode_duration_object(object),
                fact: u32::from(fact.tag()),
            })
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => Kind::CompareCharacteristics(wire::DurationCharacteristicComparison {
            left_object: encode_duration_object(left_object),
            left: encode_duration_characteristic(left),
            comparison: match comparison {
                vizier_rules::DurationComparison::LessThanOrEqual => {
                    wire::DurationComparison::LessThanOrEqual as i32
                }
            },
            right_object: encode_duration_object(right_object),
            right: encode_duration_characteristic(right),
        }),
    };
    wire::DurationCondition { kind: Some(kind) }
}

pub(crate) fn decode_duration_condition(
    value: wire::DurationCondition,
) -> Result<vizier_rules::DurationCondition, WireError> {
    use wire::duration_condition::Kind;
    Ok(match required(value.kind, "duration_condition.kind")? {
        Kind::ObjectHasCounter(condition) => vizier_rules::DurationCondition::ObjectHasCounter {
            object: decode_duration_object(condition.object)?,
            counter: vizier_rules::CounterKind::from_runtime_tag(i64::from(condition.counter))
                .ok_or_else(|| {
                    WireError::new(
                        super::WireErrorKind::InvalidEnum,
                        "duration_counter_condition.counter",
                    )
                })?,
        },
        Kind::ObjectIsTapped(object) => vizier_rules::DurationCondition::ObjectIsTapped {
            object: decode_duration_object(object)?,
        },
        Kind::ObjectInState(condition) => vizier_rules::DurationCondition::ObjectInState {
            object: decode_duration_object(condition.object)?,
            fact: u8::try_from(condition.fact)
                .ok()
                .and_then(vizier_rules::ObjectStateFact::from_tag)
                .ok_or_else(|| {
                    WireError::new(
                        super::WireErrorKind::InvalidEnum,
                        "duration_state_condition.fact",
                    )
                })?,
        },
        Kind::ObjectControlledBy(condition) => {
            vizier_rules::DurationCondition::ObjectControlledBy {
                object: decode_duration_object(condition.object)?,
                player: match wire::DurationPlayer::try_from(condition.player) {
                    Ok(wire::DurationPlayer::EffectController) => {
                        vizier_rules::DurationPlayer::EffectController
                    }
                    // No condition reads the player of a permission.
                    Ok(
                        wire::DurationPlayer::Unspecified | wire::DurationPlayer::PermittedPlayer,
                    )
                    | Err(_) => {
                        return Err(WireError::new(
                            super::WireErrorKind::InvalidEnum,
                            "duration_controller_condition.player",
                        ));
                    }
                },
            }
        }
        Kind::CompareCharacteristics(comparison) => {
            vizier_rules::DurationCondition::CompareCharacteristics {
                left_object: decode_duration_object(comparison.left_object)?,
                left: decode_duration_characteristic(comparison.left)?,
                comparison: match wire::DurationComparison::try_from(comparison.comparison) {
                    Ok(wire::DurationComparison::LessThanOrEqual) => {
                        vizier_rules::DurationComparison::LessThanOrEqual
                    }
                    Ok(wire::DurationComparison::Unspecified) | Err(_) => {
                        return Err(WireError::new(
                            super::WireErrorKind::InvalidEnum,
                            "duration_characteristic_comparison.comparison",
                        ));
                    }
                },
                right_object: decode_duration_object(comparison.right_object)?,
                right: decode_duration_characteristic(comparison.right)?,
            }
        }
    })
}

fn encode_duration_object(value: vizier_rules::DurationObject) -> i32 {
    match value {
        vizier_rules::DurationObject::Source => wire::DurationObject::Source as i32,
        vizier_rules::DurationObject::Affected => wire::DurationObject::Affected as i32,
    }
}

fn decode_duration_object(value: i32) -> Result<vizier_rules::DurationObject, WireError> {
    match wire::DurationObject::try_from(value) {
        Ok(wire::DurationObject::Source) => Ok(vizier_rules::DurationObject::Source),
        Ok(wire::DurationObject::Affected) => Ok(vizier_rules::DurationObject::Affected),
        Ok(wire::DurationObject::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::InvalidEnum,
            "duration_condition.object",
        )),
    }
}

fn encode_duration_characteristic(value: vizier_rules::DurationCharacteristic) -> i32 {
    match value {
        vizier_rules::DurationCharacteristic::Power => wire::DurationCharacteristic::Power as i32,
    }
}

fn decode_duration_characteristic(
    value: i32,
) -> Result<vizier_rules::DurationCharacteristic, WireError> {
    match wire::DurationCharacteristic::try_from(value) {
        Ok(wire::DurationCharacteristic::Power) => Ok(vizier_rules::DurationCharacteristic::Power),
        Ok(wire::DurationCharacteristic::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::InvalidEnum,
            "duration_condition.characteristic",
        )),
    }
}

fn encode_affected(value: &AffectedSetPolicy) -> wire::AffectedSetPolicy {
    use wire::affected_set_policy::Kind;
    wire::AffectedSetPolicy {
        kind: Some(match value {
            AffectedSetPolicy::Dynamic(selector) => {
                Kind::DynamicSelector(encode_selector_id(*selector))
            }
            AffectedSetPolicy::Locked(objects) => Kind::Locked(wire::ObjectReferenceList {
                objects: objects.iter().map(encode_reference).collect(),
            }),
            AffectedSetPolicy::LockedSpellToPermanent(objects) => {
                Kind::LockedSpellToPermanent(wire::ObjectReferenceList {
                    objects: objects.iter().map(encode_reference).collect(),
                })
            }
            AffectedSetPolicy::PerPart(parts) => Kind::PerPart(wire::PartAffectedSetList {
                parts: parts.iter().map(encode_part_affected).collect(),
            }),
        }),
    }
}

fn decode_affected(value: wire::AffectedSetPolicy) -> Result<AffectedSetPolicy, WireError> {
    use wire::affected_set_policy::Kind;
    match required(value.kind, "affected.kind")? {
        Kind::DynamicSelector(value) => Ok(AffectedSetPolicy::Dynamic(decode_selector_id(
            Some(value),
            "affected.dynamic_selector",
        )?)),
        Kind::Locked(value) => {
            bounded(value.objects.len(), "affected.locked")?;
            value
                .objects
                .into_iter()
                .map(decode_reference)
                .collect::<Result<_, _>>()
                .map(AffectedSetPolicy::Locked)
        }
        Kind::LockedSpellToPermanent(value) => {
            bounded(value.objects.len(), "affected.locked_spell_to_permanent")?;
            value
                .objects
                .into_iter()
                .map(decode_reference)
                .collect::<Result<_, _>>()
                .map(AffectedSetPolicy::LockedSpellToPermanent)
        }
        Kind::PerPart(value) => {
            bounded(value.parts.len(), "affected.per_part")?;
            value
                .parts
                .into_iter()
                .map(decode_part_affected)
                .collect::<Result<_, _>>()
                .map(AffectedSetPolicy::PerPart)
        }
    }
}

fn encode_part_affected(value: &PartAffectedSet) -> wire::PartAffectedSet {
    let PartAffectedSet { part, objects } = value;
    wire::PartAffectedSet {
        part: u32::from(*part),
        objects: objects.iter().map(encode_reference).collect(),
    }
}

fn decode_part_affected(value: wire::PartAffectedSet) -> Result<PartAffectedSet, WireError> {
    bounded(value.objects.len(), "part_affected.objects")?;
    Ok(PartAffectedSet {
        part: u16::try_from(value.part)
            .map_err(|_| WireError::new(super::WireErrorKind::OutOfRange, "part_affected.part"))?,
        objects: value
            .objects
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
    })
}

fn encode_layer_part(value: &LayerPart, capture_count: usize) -> wire::LayerPart {
    let LayerPart {
        layer,
        operation,
        capture_range,
        timestamp,
        depends_on,
        reads,
        writes,
    } = value;
    wire::LayerPart {
        layer: Some(encode_layer(*layer)),
        operation: Some(encode_effect_kind_id(*operation)),
        capture_range: (capture_range.start != 0
            || usize::from(capture_range.end) != capture_count)
            .then(|| wire::EffectCaptureRange {
                start: u32::from(capture_range.start),
                end: u32::from(capture_range.end),
            }),
        timestamp: timestamp.0,
        depends_on: depends_on.iter().copied().map(encode_entity).collect(),
        reads: reads
            .iter()
            .copied()
            .map(encode_effect_dependency_id)
            .collect(),
        writes: writes
            .iter()
            .copied()
            .map(encode_effect_dependency_id)
            .collect(),
    }
}

fn decode_layer_part(value: wire::LayerPart, capture_count: usize) -> Result<LayerPart, WireError> {
    bounded(value.depends_on.len(), "layer_part.depends_on")?;
    bounded(value.reads.len(), "layer_part.reads")?;
    bounded(value.writes.len(), "layer_part.writes")?;
    Ok(LayerPart {
        layer: decode_layer(required(value.layer, "layer_part.layer")?)?,
        operation: decode_effect_kind_id(value.operation, "layer_part.operation")?,
        capture_range: decode_capture_range(value.capture_range, capture_count)?,
        timestamp: Timestamp(value.timestamp),
        depends_on: value
            .depends_on
            .into_iter()
            .map(decode_entity)
            .collect::<Result<_, _>>()?,
        reads: value
            .reads
            .into_iter()
            .map(|value| decode_effect_dependency_id(Some(value), "layer_part.reads"))
            .collect::<Result<_, _>>()?,
        writes: value
            .writes
            .into_iter()
            .map(|value| decode_effect_dependency_id(Some(value), "layer_part.writes"))
            .collect::<Result<_, _>>()?,
    })
}

fn decode_capture_range(
    value: Option<wire::EffectCaptureRange>,
    capture_count: usize,
) -> Result<std::ops::Range<u16>, WireError> {
    let invalid = || WireError::new(super::WireErrorKind::OutOfRange, "layer_part.capture_range");
    let range = match value {
        Some(value) => {
            u16::try_from(value.start).map_err(|_| invalid())?
                ..u16::try_from(value.end).map_err(|_| invalid())?
        }
        None => 0..u16::try_from(capture_count).map_err(|_| invalid())?,
    };
    if range.start > range.end || usize::from(range.end) > capture_count {
        return Err(invalid());
    }
    Ok(range)
}

fn encode_layer(value: ContinuousLayer) -> wire::LayerAddress {
    let (layer, power_toughness_sublayer) = match value {
        ContinuousLayer::Copy => (wire::ContinuousLayer::Copy, None),
        ContinuousLayer::Control => (wire::ContinuousLayer::Control, None),
        ContinuousLayer::Text => (wire::ContinuousLayer::Text, None),
        ContinuousLayer::Type => (wire::ContinuousLayer::Type, None),
        ContinuousLayer::Color => (wire::ContinuousLayer::Color, None),
        ContinuousLayer::Ability => (wire::ContinuousLayer::Ability, None),
        ContinuousLayer::PowerToughness(value) => (
            wire::ContinuousLayer::PowerToughness,
            Some(encode_pt_layer(value)),
        ),
    };
    wire::LayerAddress {
        layer: layer as i32,
        power_toughness_sublayer,
    }
}

fn decode_layer(value: wire::LayerAddress) -> Result<ContinuousLayer, WireError> {
    match (
        wire::ContinuousLayer::try_from(value.layer),
        value.power_toughness_sublayer,
    ) {
        (Ok(wire::ContinuousLayer::Copy), None) => Ok(ContinuousLayer::Copy),
        (Ok(wire::ContinuousLayer::Control), None) => Ok(ContinuousLayer::Control),
        (Ok(wire::ContinuousLayer::Text), None) => Ok(ContinuousLayer::Text),
        (Ok(wire::ContinuousLayer::Type), None) => Ok(ContinuousLayer::Type),
        (Ok(wire::ContinuousLayer::Color), None) => Ok(ContinuousLayer::Color),
        (Ok(wire::ContinuousLayer::Ability), None) => Ok(ContinuousLayer::Ability),
        (Ok(wire::ContinuousLayer::PowerToughness), Some(value)) => {
            decode_pt_layer(value).map(ContinuousLayer::PowerToughness)
        }
        _ => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "layer_address",
        )),
    }
}

const fn encode_pt_layer(value: PowerToughnessLayer) -> i32 {
    match value {
        PowerToughnessLayer::CharacteristicDefining => {
            wire::PowerToughnessLayer::CharacteristicDefining as i32
        }
        PowerToughnessLayer::Set => wire::PowerToughnessLayer::Set as i32,
        PowerToughnessLayer::Modify => wire::PowerToughnessLayer::Modify as i32,
        PowerToughnessLayer::Counters => wire::PowerToughnessLayer::Counters as i32,
        PowerToughnessLayer::Switch => wire::PowerToughnessLayer::Switch as i32,
    }
}

fn decode_pt_layer(value: i32) -> Result<PowerToughnessLayer, WireError> {
    match wire::PowerToughnessLayer::try_from(value) {
        Ok(wire::PowerToughnessLayer::CharacteristicDefining) => {
            Ok(PowerToughnessLayer::CharacteristicDefining)
        }
        Ok(wire::PowerToughnessLayer::Set) => Ok(PowerToughnessLayer::Set),
        Ok(wire::PowerToughnessLayer::Modify) => Ok(PowerToughnessLayer::Modify),
        Ok(wire::PowerToughnessLayer::Counters) => Ok(PowerToughnessLayer::Counters),
        Ok(wire::PowerToughnessLayer::Switch) => Ok(PowerToughnessLayer::Switch),
        Ok(wire::PowerToughnessLayer::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "power_toughness_layer",
        )),
    }
}

fn encode_replacement(value: &ReplacementEffect) -> wire::ReplacementEffect {
    let ReplacementEffect {
        proposal_kind,
        predicate,
        priority,
        remaining,
    } = value;
    wire::ReplacementEffect {
        proposal_kind: encode_proposal_kind(*proposal_kind),
        predicate: predicate.map(encode_predicate_id),
        priority: Some(encode_replacement_class_id(*priority)),
        remaining: remaining.map(vizier_core::CheckedI64::get),
    }
}

fn decode_replacement(value: wire::ReplacementEffect) -> Result<ReplacementEffect, WireError> {
    Ok(ReplacementEffect {
        proposal_kind: decode_proposal_kind(value.proposal_kind)?,
        predicate: value
            .predicate
            .map(|value| decode_predicate_id(Some(value), "replacement.predicate"))
            .transpose()?,
        priority: decode_replacement_class_id(value.priority, "replacement.priority")?,
        remaining: value.remaining.map(vizier_core::CheckedI64::new),
    })
}

fn encode_prevention(value: &PreventionEffect) -> wire::PreventionEffect {
    let PreventionEffect {
        proposal_kind,
        predicate,
        priority,
        shield,
    } = value;
    wire::PreventionEffect {
        proposal_kind: encode_proposal_kind(*proposal_kind),
        predicate: predicate.map(encode_predicate_id),
        priority: Some(encode_replacement_class_id(*priority)),
        shield: shield.get(),
    }
}

fn decode_prevention(value: wire::PreventionEffect) -> Result<PreventionEffect, WireError> {
    Ok(PreventionEffect {
        proposal_kind: decode_proposal_kind(value.proposal_kind)?,
        predicate: value
            .predicate
            .map(|value| decode_predicate_id(Some(value), "prevention.predicate"))
            .transpose()?,
        priority: decode_replacement_class_id(value.priority, "prevention.priority")?,
        shield: vizier_core::CheckedI64::new(value.shield),
    })
}

fn encode_proposal_kind(value: vizier_rules::ProposalKind) -> i32 {
    match value {
        vizier_rules::ProposalKind::Damage => wire::ProposalKind::Damage.into(),
        vizier_rules::ProposalKind::LifeChange => wire::ProposalKind::LifeChange.into(),
        vizier_rules::ProposalKind::ZoneMove => wire::ProposalKind::ZoneChange.into(),
        vizier_rules::ProposalKind::Draw => wire::ProposalKind::DrawCards.into(),
        vizier_rules::ProposalKind::CounterChange => wire::ProposalKind::CounterChange.into(),
        // Copy-token programs lower to the ordinary token-creation event
        // before state is serialized, so the state wire tag remains the
        // compatible create-token event tag.
        vizier_rules::ProposalKind::CreateToken | vizier_rules::ProposalKind::CreateTokenCopy => {
            wire::ProposalKind::CreateToken.into()
        }
        vizier_rules::ProposalKind::Discard => wire::ProposalKind::Discard.into(),
        vizier_rules::ProposalKind::TapState => wire::ProposalKind::TapState.into(),
        vizier_rules::ProposalKind::Reveal => wire::ProposalKind::Reveal.into(),
        vizier_rules::ProposalKind::RecordChosenValue => {
            wire::ProposalKind::RecordChosenValue.into()
        }
        vizier_rules::ProposalKind::DestroyObjects => wire::ProposalKind::DestroyObjects.into(),
    }
}

fn decode_proposal_kind(value: i32) -> Result<vizier_rules::ProposalKind, WireError> {
    match wire::ProposalKind::try_from(value) {
        Ok(wire::ProposalKind::Damage) => Ok(vizier_rules::ProposalKind::Damage),
        Ok(wire::ProposalKind::LifeChange) => Ok(vizier_rules::ProposalKind::LifeChange),
        Ok(wire::ProposalKind::ZoneChange) => Ok(vizier_rules::ProposalKind::ZoneMove),
        Ok(wire::ProposalKind::DrawCards) => Ok(vizier_rules::ProposalKind::Draw),
        Ok(wire::ProposalKind::CounterChange) => Ok(vizier_rules::ProposalKind::CounterChange),
        Ok(wire::ProposalKind::CreateToken) => Ok(vizier_rules::ProposalKind::CreateToken),
        Ok(wire::ProposalKind::Discard) => Ok(vizier_rules::ProposalKind::Discard),
        Ok(wire::ProposalKind::TapState) => Ok(vizier_rules::ProposalKind::TapState),
        Ok(wire::ProposalKind::Reveal) => Ok(vizier_rules::ProposalKind::Reveal),
        Ok(wire::ProposalKind::RecordChosenValue) => {
            Ok(vizier_rules::ProposalKind::RecordChosenValue)
        }
        Ok(wire::ProposalKind::DestroyObjects) => Ok(vizier_rules::ProposalKind::DestroyObjects),
        Ok(wire::ProposalKind::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::UnknownTag,
            "proposal_kind",
        )),
    }
}

fn encode_query(value: &RuleQueryEffect) -> wire::RuleQueryEffect {
    let RuleQueryEffect {
        kind,
        query,
        predicate,
        priority,
    } = value;
    wire::RuleQueryEffect {
        kind: match kind {
            RuleQueryKind::Permission => wire::RuleQueryKind::Permission as i32,
            RuleQueryKind::Restriction => wire::RuleQueryKind::Restriction as i32,
            RuleQueryKind::Requirement => wire::RuleQueryKind::Requirement as i32,
        },
        query: Some(encode_rule_tag(*query)),
        predicate: predicate.map(encode_predicate_id),
        priority: i32::from(*priority),
    }
}

fn decode_query(value: wire::RuleQueryEffect) -> Result<RuleQueryEffect, WireError> {
    let kind = match wire::RuleQueryKind::try_from(value.kind)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, "rule_query.kind"))?
    {
        wire::RuleQueryKind::Permission => RuleQueryKind::Permission,
        wire::RuleQueryKind::Restriction => RuleQueryKind::Restriction,
        wire::RuleQueryKind::Requirement => RuleQueryKind::Requirement,
        wire::RuleQueryKind::Unspecified => {
            return Err(WireError::new(
                super::WireErrorKind::UnknownEnum,
                "rule_query.kind",
            ));
        }
    };
    Ok(RuleQueryEffect {
        kind,
        query: decode_rule_tag(value.query, "rule_query.query")?,
        predicate: value
            .predicate
            .map(|value| decode_predicate_id(Some(value), "rule_query.predicate"))
            .transpose()?,
        priority: i16::try_from(value.priority)
            .map_err(|_| WireError::new(super::WireErrorKind::OutOfRange, "rule_query.priority"))?,
    })
}

fn encode_delayed_trigger(value: DelayedTriggerEffect) -> wire::DelayedTriggerEffect {
    let DelayedTriggerEffect {
        event_kind,
        ability,
        predicate,
        source_policy,
        cancellation_cost,
    } = value;
    wire::DelayedTriggerEffect {
        event_kind: Some(encode_rule_tag(event_kind)),
        ability: Some(encode_ability_definition_id(ability)),
        predicate: predicate.map(encode_predicate_id),
        source_policy: encode_source_policy(source_policy) as i32,
        cancellation_cost: cancellation_cost.map(CheckedI64::get),
    }
}

fn decode_delayed_trigger(
    value: wire::DelayedTriggerEffect,
) -> Result<DelayedTriggerEffect, WireError> {
    Ok(DelayedTriggerEffect {
        event_kind: decode_rule_tag(value.event_kind, "delayed_trigger.event_kind")?,
        ability: decode_ability_definition_id(value.ability, "delayed_trigger.ability")?,
        predicate: value
            .predicate
            .map(|value| decode_predicate_id(Some(value), "delayed_trigger.predicate"))
            .transpose()?,
        source_policy: decode_source_policy(value.source_policy)?,
        cancellation_cost: value.cancellation_cost.map(CheckedI64::new),
    })
}

const fn encode_source_policy(value: SourceSnapshotPolicy) -> wire::SourceSnapshotPolicy {
    match value {
        SourceSnapshotPolicy::Live => wire::SourceSnapshotPolicy::Live,
        SourceSnapshotPolicy::LastKnownAtCreation => {
            wire::SourceSnapshotPolicy::LastKnownAtCreation
        }
        SourceSnapshotPolicy::LastKnownAtTrigger => wire::SourceSnapshotPolicy::LastKnownAtTrigger,
    }
}

fn decode_source_policy(value: i32) -> Result<SourceSnapshotPolicy, WireError> {
    match wire::SourceSnapshotPolicy::try_from(value).map_err(|_| {
        WireError::new(
            super::WireErrorKind::UnknownEnum,
            "delayed_trigger.source_policy",
        )
    })? {
        wire::SourceSnapshotPolicy::Live => Ok(SourceSnapshotPolicy::Live),
        wire::SourceSnapshotPolicy::LastKnownAtCreation => {
            Ok(SourceSnapshotPolicy::LastKnownAtCreation)
        }
        wire::SourceSnapshotPolicy::LastKnownAtTrigger => {
            Ok(SourceSnapshotPolicy::LastKnownAtTrigger)
        }
        wire::SourceSnapshotPolicy::Unspecified => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "delayed_trigger.source_policy",
        )),
    }
}

fn encode_scheduled(value: &ScheduledEffect) -> wire::ScheduledEffect {
    let ScheduledEffect {
        operation,
        event_kind,
        armed_at,
        tracked,
    } = value;
    wire::ScheduledEffect {
        operation: Some(encode_effect_kind_id(*operation)),
        event_kind: Some(encode_rule_tag(*event_kind)),
        armed_at: Some(core::EventSeq { value: armed_at.0 }),
        tracked: tracked.iter().map(encode_reference).collect(),
    }
}

fn decode_scheduled(value: wire::ScheduledEffect) -> Result<ScheduledEffect, WireError> {
    bounded(value.tracked.len(), "scheduled.tracked")?;
    Ok(ScheduledEffect {
        operation: decode_effect_kind_id(value.operation, "scheduled.operation")?,
        event_kind: decode_rule_tag(value.event_kind, "scheduled.event_kind")?,
        armed_at: EventSeq(required(value.armed_at, "scheduled.armed_at")?.value),
        tracked: value
            .tracked
            .into_iter()
            .map(decode_reference)
            .collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
#[path = "effect_tests.rs"]
mod tests;
