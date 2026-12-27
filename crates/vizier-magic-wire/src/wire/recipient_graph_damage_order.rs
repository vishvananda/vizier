//! Damage prevention choices in the recipient graph.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, DamageInterceptionKind, SemanticCombatDamageChoice, SemanticDamageOrderOption,
    SemanticDamageOrderSubject, SemanticDamageShare, SemanticObjectReference,
    SemanticPendingDamageOrder, SemanticReferenceTarget,
};

use super::mana_choice::{encode_selected_source, semantic_selected_source};
use super::{
    WireError, WireErrorKind, Wired, decode_reference, decode_semantic_target,
    encode_semantic_target, ids, nonzero, proto, required,
};

const MAX_OPTIONS: usize = vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES;

pub(super) fn encode(value: &SemanticPendingDamageOrder) -> Wired<proto::PendingDamageOrder> {
    if value.options.is_empty() || value.options.len() > MAX_OPTIONS {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_damage_order.options",
        ));
    }
    validate_continuation(&value.prior_answers, value.incoming_spell_damage)?;
    validate_target(&value.affected, "graph.pending_damage_order.affected")?;
    let subject = match &value.subject {
        SemanticDamageOrderSubject::Spell(spell) => {
            nonzero(spell.0, "graph.pending_damage_order.spell")?;
            proto::pending_damage_order::Subject::Spell(spell.0)
        }
        SemanticDamageOrderSubject::Ability(ability) => {
            proto::pending_damage_order::Subject::Ability(nonzero(
                ability.0,
                "graph.pending_damage_order.ability",
            )?)
        }
        SemanticDamageOrderSubject::AbilityPayment {
            ability,
            payer,
            prior,
        } => {
            if prior.len() > MAX_OPTIONS {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "graph.pending_damage_order.ability_payment.prior",
                ));
            }
            proto::pending_damage_order::Subject::AbilityPayment(proto::AbilityDamagePayment {
                ability: nonzero(
                    ability.0,
                    "graph.pending_damage_order.ability_payment.ability",
                )?,
                payer: payer.0,
                prior: prior.iter().map(encode_option).collect::<Wired<_>>()?,
            })
        }
        SemanticDamageOrderSubject::CombatStep => {
            proto::pending_damage_order::Subject::CombatStep(true)
        }
        SemanticDamageOrderSubject::CombatAssignment(choices) => {
            if choices.is_empty() || choices.len() > MAX_OPTIONS {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "graph.pending_damage_order.assignment",
                ));
            }
            let divisions = choices
                .iter()
                .map(|choice| {
                    nonzero(
                        choice.source.0,
                        "graph.pending_damage_order.assignment.source",
                    )?;
                    validate_target(
                        &choice.recipient,
                        "graph.pending_damage_order.assignment.recipient",
                    )?;
                    if choice.amount < 0 {
                        return Err(WireError::new(
                            WireErrorKind::OutOfRange,
                            "graph.pending_damage_order.assignment.amount",
                        ));
                    }
                    Ok(proto::CombatDamageDivision {
                        source: choice.source.0,
                        recipient: Some(encode_semantic_target(&choice.recipient)?),
                        amount: choice.amount,
                    })
                })
                .collect::<Wired<Vec<_>>>()?;
            proto::pending_damage_order::Subject::CombatAssignment(proto::CombatDamageAssignments {
                divisions,
            })
        }
        SemanticDamageOrderSubject::ManaActivation(activation) => {
            nonzero(
                activation.source.0,
                "graph.pending_damage_order.mana_activation",
            )?;
            proto::pending_damage_order::Subject::ManaActivation(encode_selected_source(activation))
        }
    };
    Ok(proto::PendingDamageOrder {
        subject: Some(subject),
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        affected: Some(encode_semantic_target(&value.affected)?),
        prior_answers: value.prior_answers.clone(),
        incoming_spell_damage: value.incoming_spell_damage,
        options: value
            .options
            .iter()
            .map(encode_option)
            .collect::<Wired<_>>()?,
    })
}

pub(super) fn decode(value: proto::PendingDamageOrder) -> Wired<SemanticPendingDamageOrder> {
    if value.options.is_empty() || value.options.len() > MAX_OPTIONS {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_damage_order.options",
        ));
    }
    validate_continuation(&value.prior_answers, value.incoming_spell_damage)?;
    let affected = decode_target(
        required(value.affected, "graph.pending_damage_order.affected")?,
        "graph.pending_damage_order.affected",
    )?;
    let subject = match required(value.subject, "graph.pending_damage_order.subject")? {
        proto::pending_damage_order::Subject::Spell(spell) => SemanticDamageOrderSubject::Spell(
            AnalysisHandle(nonzero(spell, "graph.pending_damage_order.spell")?),
        ),
        proto::pending_damage_order::Subject::Ability(ability) => {
            SemanticDamageOrderSubject::Ability(AnalysisHandle(nonzero(
                ability,
                "graph.pending_damage_order.ability",
            )?))
        }
        proto::pending_damage_order::Subject::AbilityPayment(payment) => {
            if payment.prior.len() > MAX_OPTIONS {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "graph.pending_damage_order.ability_payment.prior",
                ));
            }
            SemanticDamageOrderSubject::AbilityPayment {
                ability: AnalysisHandle(nonzero(
                    payment.ability,
                    "graph.pending_damage_order.ability_payment.ability",
                )?),
                payer: PlayerId(payment.payer),
                prior: payment
                    .prior
                    .into_iter()
                    .map(decode_option)
                    .collect::<Wired<_>>()?,
            }
        }
        proto::pending_damage_order::Subject::CombatStep(true) => {
            SemanticDamageOrderSubject::CombatStep
        }
        proto::pending_damage_order::Subject::CombatStep(false) => {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.pending_damage_order.combat_step",
            ));
        }
        proto::pending_damage_order::Subject::CombatAssignment(assignments) => {
            if assignments.divisions.is_empty() || assignments.divisions.len() > MAX_OPTIONS {
                return Err(WireError::new(
                    WireErrorKind::OutOfRange,
                    "graph.pending_damage_order.assignment",
                ));
            }
            SemanticDamageOrderSubject::CombatAssignment(
                assignments
                    .divisions
                    .into_iter()
                    .map(|division| {
                        if division.amount < 0 {
                            return Err(WireError::new(
                                WireErrorKind::OutOfRange,
                                "graph.pending_damage_order.assignment.amount",
                            ));
                        }
                        Ok(SemanticCombatDamageChoice {
                            source: AnalysisHandle(nonzero(
                                division.source,
                                "graph.pending_damage_order.assignment.source",
                            )?),
                            recipient: decode_target(
                                required(
                                    division.recipient,
                                    "graph.pending_damage_order.assignment.recipient",
                                )?,
                                "graph.pending_damage_order.assignment.recipient",
                            )?,
                            amount: division.amount,
                        })
                    })
                    .collect::<Wired<Vec<_>>>()?,
            )
        }
        proto::pending_damage_order::Subject::ManaActivation(activation) => {
            SemanticDamageOrderSubject::ManaActivation(semantic_selected_source(
                activation,
                "graph.pending_damage_order.mana_activation",
            )?)
        }
    };
    Ok(SemanticPendingDamageOrder {
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        affected,
        prior_answers: value.prior_answers,
        incoming_spell_damage: value.incoming_spell_damage,
        options: value
            .options
            .into_iter()
            .map(decode_option)
            .collect::<Wired<_>>()?,
    })
}

fn validate_continuation(answers: &[u32], incoming: Option<i64>) -> Wired<()> {
    if answers.len() > MAX_OPTIONS {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_damage_order.prior_answers",
        ));
    }
    for &answer in answers {
        nonzero(
            u64::from(answer),
            "graph.pending_damage_order.prior_answers",
        )?;
    }
    if incoming.is_some_and(|amount| amount <= 0) {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_damage_order.incoming_spell_damage",
        ));
    }
    Ok(())
}

fn encode_option(option: &SemanticDamageOrderOption) -> Wired<proto::DamageOrderOption> {
    nonzero(
        u64::from(option.id),
        "graph.pending_damage_order.options.id",
    )?;
    Ok(proto::DamageOrderOption {
        id: option.id,
        kind: match option.kind {
            DamageInterceptionKind::Prevention => 1,
            DamageInterceptionKind::Redirection => 2,
            DamageInterceptionKind::Decline => 3,
            DamageInterceptionKind::Replacement => 4,
        },
        basis: option
            .basis
            .map(crate::wire::domain_codec::encode_damage_interception_basis),
        source: option
            .source
            .map(|source| nonzero(source.0, "graph.pending_damage_order.options.source"))
            .transpose()?,
        share: option.share.map(encode_share).transpose()?,
    })
}

fn encode_share(share: SemanticDamageShare) -> Wired<proto::DamageOrderShare> {
    use proto::damage_order_share::Recipient;
    let field = "graph.pending_damage_order.options.share";
    validate_target(&share.recipient, field)?;
    Ok(proto::DamageOrderShare {
        recipient: Some(match share.recipient {
            SemanticReferenceTarget::Player(player) => Recipient::Player(player.0),
            SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
                Recipient::Object(handle.0)
            }
            SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
            | SemanticReferenceTarget::Team(_)
            | SemanticReferenceTarget::DepartedAbility => {
                return Err(WireError::new(WireErrorKind::InvalidDomain, field));
            }
        }),
        dealer: share
            .dealer
            .map(|dealer| nonzero(dealer.0, field))
            .transpose()?,
        amount: share.amount,
    })
}

fn decode_share(share: proto::DamageOrderShare) -> Wired<SemanticDamageShare> {
    use proto::damage_order_share::Recipient;
    let field = "graph.pending_damage_order.options.share";
    let recipient = match share.recipient {
        Some(Recipient::Player(player)) => SemanticReferenceTarget::Player(PlayerId(player)),
        Some(Recipient::Object(handle)) => SemanticReferenceTarget::Object(
            SemanticObjectReference::Present(AnalysisHandle(nonzero(handle, field)?)),
        ),
        None => return Err(WireError::new(WireErrorKind::InvalidDomain, field)),
    };
    if share.amount < 0 {
        return Err(WireError::new(WireErrorKind::InvalidDomain, field));
    }
    Ok(SemanticDamageShare {
        dealer: share
            .dealer
            .map(|dealer| nonzero(dealer, field).map(AnalysisHandle))
            .transpose()?,
        recipient,
        amount: share.amount,
    })
}

fn decode_option(option: proto::DamageOrderOption) -> Wired<SemanticDamageOrderOption> {
    nonzero(
        u64::from(option.id),
        "graph.pending_damage_order.options.id",
    )?;
    Ok(SemanticDamageOrderOption {
        id: option.id,
        kind: match option.kind {
            1 => DamageInterceptionKind::Prevention,
            2 => DamageInterceptionKind::Redirection,
            3 => DamageInterceptionKind::Decline,
            4 => DamageInterceptionKind::Replacement,
            _ => {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.pending_damage_order.options.kind",
                ));
            }
        },
        basis: option
            .basis
            .map(|basis| {
                crate::wire::domain_codec::decode_damage_interception_basis(
                    basis,
                    "graph.pending_damage_order.options.basis",
                )
            })
            .transpose()?,
        source: option
            .source
            .map(|source| {
                nonzero(source, "graph.pending_damage_order.options.source").map(AnalysisHandle)
            })
            .transpose()?,
        share: option.share.map(decode_share).transpose()?,
    })
}

fn decode_target(value: proto::Target, field: &'static str) -> Wired<SemanticReferenceTarget> {
    let target = decode_semantic_target(value, &|reference| {
        ids::semantic_reference(&decode_reference(reference)?)
    })?;
    validate_target(&target, field)?;
    Ok(target)
}

fn validate_target(target: &SemanticReferenceTarget, field: &'static str) -> Wired<()> {
    match target {
        SemanticReferenceTarget::Player(_) => Ok(()),
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
            nonzero(handle.0, field).map(|_| ())
        }
        SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility => {
            Err(WireError::new(WireErrorKind::InvalidDomain, field))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_option_round_trips_and_unknown_kind_is_refused() {
        let option = SemanticDamageOrderOption {
            id: 1,
            kind: DamageInterceptionKind::Replacement,
            basis: Some(vizier_magic::DamageInterceptionBasis::StaticAbility),
            source: None,
            share: None,
        };
        let mut wire = encode_option(&option).unwrap();
        assert_eq!(wire.kind, 4);
        assert_eq!(decode_option(wire).unwrap(), option);
        wire.kind = 5;
        assert_eq!(
            decode_option(wire).unwrap_err().kind,
            WireErrorKind::InvalidDomain
        );
    }
}
