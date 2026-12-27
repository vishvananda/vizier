#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, WireErrorKind, decode_ability_definition_id, decode_counter_kind_id,
    decode_damage_interception_kind, decode_entity, decode_object_id, decode_player,
    decode_program_id, encode_ability_definition_id, encode_counter_kind_id,
    encode_damage_interception_kind, encode_entity, encode_object_id, encode_player,
    encode_program_id, private, required,
};
use crate::state::DamageDealer;
use crate::wire::domain_codec::{decode_lki_id, encode_lki_id};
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
            DamageInterception::EffectPart {
                effect,
                dealer,
                affected,
                amount,
            } => Kind::EffectPart(private::StoredDamagePartInterception {
                effect: Some(encode_entity(effect)),
                dealer: Some(encode_dealer(dealer)),
                affected: Some(encode_damage_affected(affected)),
                amount: amount.get(),
            }),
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
        Kind::EffectPart(value) => decode_part(value),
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

fn encode_dealer(value: DamageDealer) -> private::stored_damage_part_interception::Dealer {
    use private::stored_damage_part_interception::Dealer;
    match value {
        DamageDealer::Live(object) => Dealer::Object(encode_object_id(object)),
        DamageDealer::LastKnown(object) => Dealer::LastKnown(encode_lki_id(object)),
    }
}

fn decode_part(
    value: private::StoredDamagePartInterception,
) -> Result<DamageInterception, WireError> {
    use private::stored_damage_part_interception::Dealer;
    if value.amount < 0 {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "damage_interception.effect_part.amount",
        ));
    }
    Ok(DamageInterception::EffectPart {
        effect: decode_entity(required(
            value.effect,
            "damage_interception.effect_part.effect",
        )?)?,
        dealer: match required(value.dealer, "damage_interception.effect_part.dealer")? {
            Dealer::Object(object) => DamageDealer::Live(decode_object_id(object)?),
            Dealer::LastKnown(object) => DamageDealer::LastKnown(decode_lki_id(
                Some(object),
                "damage_interception.effect_part.last_known",
            )?),
        },
        affected: decode_damage_affected(required(
            value.affected,
            "damage_interception.effect_part.affected",
        )?)?,
        amount: vizier_core::CheckedI64::new(value.amount),
    })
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

/// The kinds that the engine gives an option for each interception. A created
/// effect prevents, redirects or changes an amount (rules 614.1 and 615.1), and
/// so does a static damage rule.
fn offers_kind(interception: DamageInterception, kind: crate::DamageInterceptionKind) -> bool {
    use crate::DamageInterceptionKind::{Decline, Prevention, Redirection, Replacement};
    match interception {
        DamageInterception::Effect(_) => matches!(kind, Prevention | Redirection | Replacement),
        DamageInterception::EffectForObject { .. } => matches!(kind, Redirection),
        DamageInterception::DeclineForObject { .. } => matches!(kind, Decline),
        DamageInterception::StaticAbility { .. } => matches!(kind, Prevention | Redirection),
        DamageInterception::StaticAbilityForOccurrence { .. } => matches!(kind, Replacement),
        DamageInterception::StaticAbilityForAffected { .. } => {
            matches!(kind, Prevention | Replacement)
        }
        DamageInterception::EffectPart { .. } => matches!(kind, Prevention | Redirection),
        DamageInterception::CounterBacked { .. } | DamageInterception::ShieldCounter { .. } => {
            matches!(kind, Prevention)
        }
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
    if !offers_kind(interception, kind) {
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

    #[test]
    fn each_interception_takes_exactly_the_kinds_the_engine_writes() {
        use crate::DamageInterceptionKind::{Decline, Prevention, Redirection, Replacement};
        let effect = EffectId::from_parts(13, 2);
        let object = ObjectId::from_parts(17, 9);
        let program = ProgramId::from_index(11);
        let written: [(DamageInterception, &[crate::DamageInterceptionKind]); 8] = [
            (
                DamageInterception::Effect(effect),
                &[Prevention, Redirection, Replacement],
            ),
            (
                DamageInterception::EffectForObject { effect, object },
                &[Redirection],
            ),
            (
                DamageInterception::DeclineForObject { effect, object },
                &[Decline],
            ),
            (
                DamageInterception::StaticAbility {
                    source: object,
                    program,
                },
                &[Prevention, Redirection],
            ),
            (
                DamageInterception::StaticAbilityForOccurrence {
                    source: object,
                    program,
                    occurrence: 2,
                },
                &[Replacement],
            ),
            (
                DamageInterception::StaticAbilityForAffected {
                    source: object,
                    program,
                    affected: crate::DamageAffected::Object(object),
                },
                &[Prevention, Replacement],
            ),
            (
                DamageInterception::CounterBacked {
                    object,
                    ability: vizier_content_magic::AbilityDefId::from_index(3),
                    counter: vizier_magic::state::CounterKindId(4),
                },
                &[Prevention],
            ),
            (DamageInterception::ShieldCounter { object }, &[Prevention]),
        ];
        for (interception, kinds) in written {
            for kind in [Prevention, Redirection, Decline, Replacement] {
                let option = DamageInterceptionOption {
                    id: 1,
                    interception,
                    kind,
                    source: None,
                };
                let decoded =
                    decode_damage_interception_option(encode_damage_interception_option(option));
                if kinds.contains(&kind) {
                    assert_eq!(decoded, Ok(option));
                } else {
                    assert_eq!(decoded.unwrap_err().kind, WireErrorKind::InvalidDomain);
                }
            }
        }
    }
}
