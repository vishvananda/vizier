#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, WireErrorKind, decode_ability_definition_id, decode_counter_kind_id,
    decode_damage_interception_kind, decode_entity, decode_object_id, decode_player,
    decode_program_id, encode_ability_definition_id, encode_counter_kind_id,
    encode_damage_interception_kind, encode_entity, encode_object_id, encode_player,
    encode_program_id, private, required,
};
use crate::{DamageAffected, DamageInterception, DamageInterceptionOption};
use vizier_core::{DecisionId, StateRevision};

pub(super) fn encode_damage_interception_selection(
    decision_id: DecisionId,
    decision_revision: StateRevision,
    option: u32,
) -> private::StoredDamageInterceptionSelectionDecision {
    private::StoredDamageInterceptionSelectionDecision {
        decision: Some(super::core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(super::core::StateRevision {
            value: decision_revision.0,
        }),
        option_id: option,
    }
}

pub(in crate::wire) fn encode_damage_interception(
    value: DamageInterception,
) -> private::StoredDamageInterception {
    use private::stored_damage_interception::Kind;
    private::StoredDamageInterception {
        kind: Some(match value {
            DamageInterception::Effect(effect) => Kind::Effect(encode_entity(effect)),
            DamageInterception::EffectForObject { effect, object } => {
                Kind::ObjectScoped(private::StoredObjectScopedDamageInterception {
                    effect: Some(encode_entity(effect)),
                    object: Some(encode_object_id(object)),
                    declined: false,
                })
            }
            DamageInterception::DeclineForObject { effect, object } => {
                Kind::ObjectScoped(private::StoredObjectScopedDamageInterception {
                    effect: Some(encode_entity(effect)),
                    object: Some(encode_object_id(object)),
                    declined: true,
                })
            }
            DamageInterception::CounterBacked {
                object,
                ability,
                counter,
            } => Kind::CounterBacked(private::StoredCounterBackedDamageInterception {
                object: Some(encode_object_id(object)),
                ability: Some(encode_ability_definition_id(ability)),
                counter: Some(encode_counter_kind_id(counter)),
            }),
            DamageInterception::StaticAbility { source, program } => {
                Kind::StaticAbility(private::StoredStaticAbilityDamageInterception {
                    source: Some(encode_object_id(source)),
                    program: Some(encode_program_id(program)),
                })
            }
            DamageInterception::StaticAbilityForOccurrence {
                source,
                program,
                occurrence,
            } => Kind::OccurrenceStatic(private::StoredOccurrenceStaticDamageInterception {
                source: Some(encode_object_id(source)),
                program: Some(encode_program_id(program)),
                occurrence,
            }),
            DamageInterception::ShieldCounter { object } => {
                Kind::ShieldCounter(encode_object_id(object))
            }
            DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected,
            } => Kind::AffectedStatic(private::StoredAffectedStaticDamageInterception {
                source: Some(encode_object_id(source)),
                program: Some(encode_program_id(program)),
                affected: Some(encode_damage_affected(affected)),
            }),
        }),
    }
}

pub(in crate::wire) fn decode_damage_interception(
    value: private::StoredDamageInterception,
) -> Result<DamageInterception, WireError> {
    use private::stored_damage_interception::Kind;
    match required(value.kind, "damage_interception.kind")? {
        Kind::Effect(effect) => decode_entity(effect).map(DamageInterception::Effect),
        Kind::ShieldCounter(object) => {
            decode_object_id(object).map(|object| DamageInterception::ShieldCounter { object })
        }
        Kind::ObjectScoped(value) => {
            let effect = decode_entity(required(
                value.effect,
                "damage_interception.object_scoped.effect",
            )?)?;
            let object = decode_object_id(required(
                value.object,
                "damage_interception.object_scoped.object",
            )?)?;
            Ok(if value.declined {
                DamageInterception::DeclineForObject { effect, object }
            } else {
                DamageInterception::EffectForObject { effect, object }
            })
        }
        Kind::CounterBacked(value) => Ok(DamageInterception::CounterBacked {
            object: decode_object_id(required(
                value.object,
                "damage_interception.counter_backed.object",
            )?)?,
            ability: decode_ability_definition_id(
                value.ability,
                "damage_interception.counter_backed.ability",
            )?,
            counter: decode_counter_kind_id(
                value.counter,
                "damage_interception.counter_backed.counter",
            )?,
        }),
        Kind::StaticAbility(value) => Ok(DamageInterception::StaticAbility {
            source: decode_object_id(required(
                value.source,
                "damage_interception.static_ability.source",
            )?)?,
            program: decode_program_id(
                value.program,
                "damage_interception.static_ability.program",
            )?,
        }),
        Kind::OccurrenceStatic(value) => {
            if value.occurrence == 0 {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "damage_interception.occurrence_static.occurrence",
                ));
            }
            Ok(DamageInterception::StaticAbilityForOccurrence {
                source: decode_object_id(required(
                    value.source,
                    "damage_interception.occurrence_static.source",
                )?)?,
                program: decode_program_id(
                    value.program,
                    "damage_interception.occurrence_static.program",
                )?,
                occurrence: value.occurrence,
            })
        }
        Kind::AffectedStatic(value) => Ok(DamageInterception::StaticAbilityForAffected {
            source: decode_object_id(required(
                value.source,
                "damage_interception.affected_static.source",
            )?)?,
            program: decode_program_id(
                value.program,
                "damage_interception.affected_static.program",
            )?,
            affected: decode_damage_affected(required(
                value.affected,
                "damage_interception.affected_static.affected",
            )?)?,
        }),
    }
}

pub(super) fn encode_damage_affected(value: DamageAffected) -> private::StoredDamageAffected {
    use private::stored_damage_affected::Kind;
    private::StoredDamageAffected {
        kind: Some(match value {
            DamageAffected::Player(player) => Kind::Player(encode_player(player)),
            DamageAffected::Object(object) => Kind::Object(encode_object_id(object)),
        }),
    }
}

pub(super) fn decode_damage_affected(
    value: private::StoredDamageAffected,
) -> Result<DamageAffected, WireError> {
    use private::stored_damage_affected::Kind;
    match required(value.kind, "damage_affected.kind")? {
        Kind::Player(player) => Ok(DamageAffected::Player(decode_player(player))),
        Kind::Object(object) => decode_object_id(object).map(DamageAffected::Object),
    }
}

pub(super) fn encode_damage_interception_option(
    value: DamageInterceptionOption,
) -> private::StoredDamageInterceptionOption {
    let DamageInterceptionOption {
        id,
        interception,
        kind,
        source,
    } = value;
    private::StoredDamageInterceptionOption {
        option_id: id,
        interception: Some(encode_damage_interception(interception)),
        kind: encode_damage_interception_kind(kind),
        source: source.map(encode_object_id),
    }
}

pub(super) fn decode_damage_interception_option(
    value: private::StoredDamageInterceptionOption,
) -> Result<DamageInterceptionOption, WireError> {
    if value.option_id == 0 {
        return Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "damage_interception_option.option_id",
        ));
    }
    let interception = decode_damage_interception(required(
        value.interception,
        "damage_interception_option.interception",
    )?)?;
    let kind = decode_damage_interception_kind(value.kind, "damage_interception_option.kind")?;
    if matches!(&interception, DamageInterception::DeclineForObject { .. })
        != (kind == crate::DamageInterceptionKind::Decline)
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "damage_interception_option.kind",
        ));
    }
    // Only a static rule that changes an amount without preventing it is a
    // replacement.
    let replaces = matches!(
        &interception,
        DamageInterception::StaticAbilityForOccurrence { .. }
    );
    let may_replace = matches!(
        &interception,
        DamageInterception::StaticAbilityForAffected { .. }
    );
    if !may_replace && replaces != (kind == crate::DamageInterceptionKind::Replacement)
        || may_replace
            && !matches!(
                kind,
                crate::DamageInterceptionKind::Replacement
                    | crate::DamageInterceptionKind::Prevention
            )
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "damage_interception_option.kind",
        ));
    }
    Ok(DamageInterceptionOption {
        id: value.option_id,
        interception,
        kind,
        source: value.source.map(decode_object_id).transpose()?,
    })
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::ProgramId;
    use vizier_core::ObjectId;
    use vizier_magic::state::EffectId;

    use super::*;

    #[test]
    fn decline_options_are_distinct_and_reject_unknown_or_mismatched_kinds() {
        let option = DamageInterceptionOption {
            id: 1,
            kind: crate::DamageInterceptionKind::Decline,
            source: None,
            interception: DamageInterception::DeclineForObject {
                effect: EffectId::from_parts(13, 2),
                object: ObjectId::from_parts(17, 9),
            },
        };
        let encoded = encode_damage_interception_option(option);
        assert_eq!(encoded.kind, 3);
        assert_eq!(decode_damage_interception_option(encoded), Ok(option));
        for invalid in [0, 999] {
            let mut value = encoded;
            value.kind = invalid;
            assert_eq!(
                decode_damage_interception_option(value).unwrap_err().kind,
                WireErrorKind::UnknownEnum
            );
        }
        let mut mistaken = encoded;
        mistaken.kind = 2;
        assert_eq!(
            decode_damage_interception_option(mistaken)
                .unwrap_err()
                .kind,
            WireErrorKind::InvalidDomain
        );
        for kind in [
            crate::DamageInterceptionKind::Prevention,
            crate::DamageInterceptionKind::Redirection,
            crate::DamageInterceptionKind::Decline,
            crate::DamageInterceptionKind::Replacement,
        ] {
            assert_eq!(
                decode_damage_interception_kind(encode_damage_interception_kind(kind), "kind"),
                Ok(kind)
            );
        }
    }

    #[test]
    fn static_damage_interception_identity_round_trips() {
        let value = DamageInterception::StaticAbility {
            source: ObjectId::from_parts(7, 3),
            program: ProgramId::from_index(11),
        };
        assert_eq!(
            decode_damage_interception(encode_damage_interception(value)),
            Ok(value)
        );
        for value in [
            DamageInterception::EffectForObject {
                effect: EffectId::from_parts(7, 3),
                object: ObjectId::from_parts(11, 5),
            },
            DamageInterception::DeclineForObject {
                effect: EffectId::from_parts(13, 2),
                object: ObjectId::from_parts(17, 9),
            },
        ] {
            assert_eq!(
                decode_damage_interception(encode_damage_interception(value)),
                Ok(value)
            );
        }
    }

    #[test]
    fn occurrence_identity_round_trips_and_zero_or_mismatched_kind_refuses() {
        let interception = DamageInterception::StaticAbilityForOccurrence {
            source: ObjectId::from_parts(7, 3),
            program: ProgramId::from_index(11),
            occurrence: 2,
        };
        assert_eq!(
            decode_damage_interception(encode_damage_interception(interception)),
            Ok(interception)
        );
        let mut zero = encode_damage_interception(interception);
        let Some(private::stored_damage_interception::Kind::OccurrenceStatic(value)) =
            zero.kind.as_mut()
        else {
            panic!("occurrence")
        };
        value.occurrence = 0;
        assert_eq!(
            decode_damage_interception(zero).unwrap_err().kind,
            WireErrorKind::InvalidDomain
        );
        let option = DamageInterceptionOption {
            id: 1,
            interception,
            kind: crate::DamageInterceptionKind::Replacement,
            source: None,
        };
        let mut encoded = encode_damage_interception_option(option);
        assert_eq!(decode_damage_interception_option(encoded), Ok(option));
        encoded.kind = 1;
        assert_eq!(
            decode_damage_interception_option(encoded).unwrap_err().kind,
            WireErrorKind::InvalidDomain
        );
    }
}
