#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, TokenDefId};
use vizier_protocol::vizier::mtg::private::v2 as private;

use super::evaluation::{bounded_items, index16, invalid};
use super::{
    WireError, WireErrorKind, decode_basic_land_type_decision, decode_location, decode_player,
    decode_reference, decode_target, encode_basic_land_type_decision, encode_location,
    encode_player, encode_reference, encode_target, required,
};
use crate::state::{CounterHolder, EvaluationValue};

#[path = "evaluation_duration.rs"]
mod duration;

/// The permanent whose counters a choice names.
pub(super) fn counter_object(source: CounterHolder) -> Option<vizier_core::ObjectId> {
    match source {
        CounterHolder::Object(object) => Some(object),
        CounterHolder::Player(_) => None,
    }
}

/// The player whose counters a choice names.
pub(super) fn counter_player(source: CounterHolder) -> Option<vizier_core::PlayerId> {
    match source {
        CounterHolder::Player(player) => Some(player),
        CounterHolder::Object(_) => None,
    }
}

pub(super) fn decode_counter_source(
    object: Option<vizier_protocol::vizier::core::v1::ObjectId>,
    player: Option<vizier_protocol::vizier::core::v1::PlayerId>,
) -> Result<Option<CounterHolder>, WireError> {
    match (object, player) {
        (Some(object), None) => Ok(Some(CounterHolder::Object(super::decode_object_id(
            object,
        )?))),
        (None, Some(player)) => Ok(Some(CounterHolder::Player(super::decode_player(player)))),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(invalid()),
    }
}

pub(super) fn encode(value: &EvaluationValue) -> private::EvaluationValue {
    use private::evaluation_value::Kind;
    private::EvaluationValue {
        kind: Some(match value {
            EvaluationValue::VoteDomain(value) => {
                Kind::VoteDomain(super::voting::encode_domain(value))
            }
            EvaluationValue::CardName(value) => {
                Kind::CardName(vizier_protocol::vizier::mtg::v2::CardNameId {
                    value: value.index(),
                })
            }
            EvaluationValue::Color(value) => Kind::Color(super::encode_color(*value)),
            EvaluationValue::BasicLandType(value) => {
                Kind::CardName(encode_basic_land_type_decision(*value))
            }
            EvaluationValue::DecisionOptions(value) => Kind::DecisionOptions(value.wire_tag()),
            EvaluationValue::CounterKind(value) => {
                Kind::CounterKind(vizier_protocol::vizier::mtg::v2::CounterKindId {
                    value: value.0,
                })
            }
            EvaluationValue::CounterKindOptions(source) => {
                Kind::CounterKindOptions(private::EvaluationCounterKinds {
                    source: source
                        .and_then(|source| counter_object(source).map(super::encode_object_id)),
                    player: source.and_then(|source| counter_player(source).map(encode_player)),
                })
            }
            EvaluationValue::PendingChoice(value) => Kind::PendingChoice(value.wire_tag()),
            EvaluationValue::Bool(value) => Kind::Boolean(*value),
            EvaluationValue::Int(value) => Kind::Integer(*value),
            EvaluationValue::Player(value) => Kind::Player(encode_player(*value)),
            EvaluationValue::Ability(value) => Kind::AbilityDefinition(value.index()),
            EvaluationValue::Object(value) => Kind::Object(encode_reference(value)),
            EvaluationValue::Region(value) => Kind::Region(encode_location(*value)),
            EvaluationValue::TokenDefinition(value) => Kind::TokenDefinition(value.index()),
            EvaluationValue::Duration(value) => Kind::Duration(duration::encode(value)),
            EvaluationValue::ScheduleBoundary(value) => {
                Kind::ScheduleBoundary(u32::from(value.tag()))
            }
            EvaluationValue::EntryValueDomain(value) => {
                Kind::EntryValueDomain(u32::from(value.tag()))
            }
            EvaluationValue::CapturedRule(value) => Kind::CapturedRule(u32::from(value.tag())),
            EvaluationValue::CombatMembership(value) => {
                Kind::CombatMembership(u32::from(value.tag()))
            }
            EvaluationValue::Target(value) => Kind::Target(encode_target(value)),
            EvaluationValue::TargetSet(values) => Kind::TargetSet(private::EvaluationTargets {
                values: values.iter().map(encode_target).collect(),
            }),
            EvaluationValue::ObjectSet(values) => Kind::ObjectSet(private::EvaluationObjects {
                values: values.iter().map(encode_reference).collect(),
            }),
            EvaluationValue::PlayerSet(values) => Kind::PlayerSet(private::EvaluationPlayers {
                values: values.iter().copied().map(encode_player).collect(),
            }),
            EvaluationValue::CreatureType(value) => {
                Kind::CreatureType(vizier_protocol::vizier::mtg::v2::SubtypeId {
                    value: value.index(),
                })
            }
            EvaluationValue::PlayerColors(values) => {
                Kind::PlayerColors(private::EvaluationPlayerColors {
                    values: values.iter().copied().map(super::encode_color).collect(),
                })
            }
            EvaluationValue::CreatureTypes(values) => {
                Kind::CreatureTypes(private::EvaluationCreatureTypes {
                    values: values
                        .iter()
                        .map(|id| vizier_protocol::vizier::mtg::v2::SubtypeId { value: id.index() })
                        .collect(),
                })
            }
            EvaluationValue::Subtype(value) => Kind::Subtype(value.clone()),
            EvaluationValue::DamageResult(value) => Kind::DamageResult(u32::from(*value)),
            EvaluationValue::ResolvedDamage(value) => {
                Kind::ResolvedDamage(super::evaluation::damage::encode_outcome(value))
            }
        }),
    }
}

pub(super) fn decode(value: private::EvaluationValue) -> Result<EvaluationValue, WireError> {
    use private::evaluation_value::Kind;
    Ok(match required(value.kind, "evaluation.value")? {
        Kind::CardName(value) => decode_basic_land_type_decision(value).map_or_else(
            || EvaluationValue::CardName(vizier_content_magic::CardNameId::from_index(value.value)),
            EvaluationValue::BasicLandType,
        ),
        Kind::Color(value) => EvaluationValue::Color(super::decode_color(value)?),
        Kind::VoteDomain(value) => {
            EvaluationValue::VoteDomain(super::voting::decode_domain(value)?)
        }
        Kind::DecisionOptions(value) => {
            EvaluationValue::DecisionOptions(super::decision_value::domain(value)?)
        }
        Kind::CounterKind(value) => {
            EvaluationValue::CounterKind(crate::state::CounterKindId(value.value))
        }
        Kind::CounterKindOptions(options) => EvaluationValue::CounterKindOptions(
            decode_counter_source(options.source, options.player)?,
        ),
        Kind::PendingChoice(value) => {
            EvaluationValue::PendingChoice(super::decision_value::domain(value)?)
        }
        Kind::Boolean(value) => EvaluationValue::Bool(value),
        Kind::Integer(value) => EvaluationValue::Int(value),
        Kind::Player(value) => EvaluationValue::Player(decode_player(value)),
        Kind::AbilityDefinition(value) => EvaluationValue::Ability(AbilityDefId::from_index(value)),
        Kind::Object(value) => EvaluationValue::Object(decode_reference(value)?),
        Kind::Region(value) => EvaluationValue::Region(decode_location(value)?),
        Kind::TokenDefinition(value) => {
            EvaluationValue::TokenDefinition(TokenDefId::from_index(value))
        }
        Kind::Duration(value) => EvaluationValue::Duration(duration::decode(value)?),
        Kind::ScheduleBoundary(value) => EvaluationValue::ScheduleBoundary(
            vizier_rules::ScheduleBoundaryKind::from_tag(tag(value)?).ok_or_else(invalid)?,
        ),
        Kind::EntryValueDomain(value) => EvaluationValue::EntryValueDomain(
            vizier_rules::EntryValueKind::from_tag(tag(value)?).ok_or_else(invalid)?,
        ),
        Kind::CapturedRule(value) => EvaluationValue::CapturedRule(
            vizier_rules::CapturedRuleKind::from_tag(tag(value)?).ok_or_else(invalid)?,
        ),
        Kind::CombatMembership(value) => EvaluationValue::CombatMembership(
            vizier_rules::CombatMembershipKind::from_tag(tag(value)?).ok_or_else(invalid)?,
        ),
        Kind::Target(value) => EvaluationValue::Target(decode_target(value)?),
        Kind::TargetSet(value) => {
            bounded_items(value.values.len())?;
            EvaluationValue::TargetSet(
                value
                    .values
                    .into_iter()
                    .map(decode_target)
                    .collect::<Result<_, _>>()?,
            )
        }
        Kind::ObjectSet(value) => {
            bounded_items(value.values.len())?;
            EvaluationValue::ObjectSet(
                value
                    .values
                    .into_iter()
                    .map(decode_reference)
                    .collect::<Result<_, _>>()?,
            )
        }
        Kind::PlayerSet(value) => {
            bounded_items(value.values.len())?;
            EvaluationValue::PlayerSet(value.values.into_iter().map(decode_player).collect())
        }
        Kind::CreatureType(value) => {
            EvaluationValue::CreatureType(vizier_content_magic::SubtypeId::from_index(value.value))
        }
        Kind::PlayerColors(value) => {
            bounded_items(value.values.len())?;
            if value.values.is_empty() {
                return Err(invalid());
            }
            EvaluationValue::PlayerColors(
                value
                    .values
                    .into_iter()
                    .map(super::decode_color)
                    .collect::<Result<_, _>>()?,
            )
        }
        Kind::CreatureTypes(value) => {
            bounded_items(value.values.len())?;
            if value.values.is_empty() {
                return Err(invalid());
            }
            EvaluationValue::CreatureTypes(
                value
                    .values
                    .into_iter()
                    .map(|id| vizier_content_magic::SubtypeId::from_index(id.value))
                    .collect(),
            )
        }
        Kind::Subtype(value) => {
            super::bounded(value.len(), "evaluation.subtype")?;
            if value.is_empty() {
                return Err(invalid());
            }
            EvaluationValue::Subtype(value)
        }
        Kind::DamageResult(value) => EvaluationValue::DamageResult(index16(value)?),
        Kind::ResolvedDamage(value) => {
            EvaluationValue::ResolvedDamage(super::evaluation::damage::decode_outcome(value)?)
        }
    })
}

fn tag(value: u32) -> Result<u8, WireError> {
    u8::try_from(value)
        .map_err(|_| WireError::new(WireErrorKind::UnknownTag, "evaluation.value.tag"))
}

#[test]
fn ordered_type_answers_preserve_repeats_and_reject_bad_lengths() {
    use vizier_content_magic::SubtypeId;
    let first = SubtypeId::from_index(17);
    let second = SubtypeId::from_index(3);
    let value = EvaluationValue::CreatureTypes(vec![first, second, first]);
    assert_eq!(decode(encode(&value)).unwrap(), value);
    for count in [0, usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1] {
        let bad = EvaluationValue::CreatureTypes(vec![first; count]);
        assert!(decode(encode(&bad)).is_err());
    }
}

#[test]
fn public_player_colors_preserve_order_and_reject_bad_domains() {
    use crate::state::Color;
    let value = EvaluationValue::PlayerColors(vec![Color::Green, Color::Red, Color::Green]);
    assert_eq!(decode(encode(&value)).unwrap(), value);
    for count in [0, usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1] {
        let bad = EvaluationValue::PlayerColors(vec![Color::White; count]);
        assert!(decode(encode(&bad)).is_err());
    }
    let mut forged = encode(&value);
    let Some(private::evaluation_value::Kind::PlayerColors(colors)) = &mut forged.kind else {
        unreachable!()
    };
    colors.values[0] = i32::MAX;
    assert!(decode(forged).is_err());
}
