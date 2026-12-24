#![forbid(clippy::wildcard_enum_match_arm)]
//! Stored payment decisions. This private codec shard shares the parent
//! module's bounded encode/decode helpers.
#[allow(
    clippy::wildcard_imports,
    reason = "this private codec shard shares the parent's bounded wire helpers"
)]
use super::*;

pub(super) fn encode_stored_payment(
    decision_id: DecisionId,
    decision_revision: StateRevision,
    choice: &crate::ManaPaymentChoice,
) -> private::StoredManaPaymentDecision {
    private::StoredManaPaymentDecision {
        replicate_ability: match choice {
            crate::ManaPaymentChoice::Replicate { ability } => Some(ability.index()),
            crate::ManaPaymentChoice::Pay(_)
            | crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Contribute { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => None,
        },
        decision: Some(core::DecisionId {
            value: decision_id.0,
        }),
        decision_revision: Some(core::StateRevision {
            value: decision_revision.0,
        }),
        choice: super::super::projection::encode_payment_choice(choice) as i32,
        splice_source: match choice {
            crate::ManaPaymentChoice::Splice { source, .. } => Some(encode_object_id(*source)),
            crate::ManaPaymentChoice::Pay(_)
            | crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Contribute { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => None,
        },
        splice_ability_ordinal: match choice {
            crate::ManaPaymentChoice::Splice {
                ability_ordinal, ..
            } => *ability_ordinal,
            crate::ManaPaymentChoice::Pay(_)
            | crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Contribute { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => 0,
        },
        assist_player: match choice {
            crate::ManaPaymentChoice::Assist { player } => Some(encode_player(*player)),
            crate::ManaPaymentChoice::Contribute { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Pay(_)
            | crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Cancel => None,
        },
        assist_amount: match choice {
            crate::ManaPaymentChoice::Contribute { amount, .. } => Some(*amount),
            crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Pay(_)
            | crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Cancel => None,
        },
        source: None,
        sacrifice: None,
        special_source: None,
        floating_unit: None,
        floating_units: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => selection.floating.clone(),
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        floating_assignments: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => selection
                .floating_assignments
                .iter()
                .map(|assignment| private::StoredFloatingManaAssignment {
                    pick: assignment.pick,
                    requirement: assignment.requirement.0,
                })
                .collect(),
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        sources: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => super::activation::encode_payment_sources(
                &selection.sources,
                &selection.triggered_mana,
            ),
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        counters: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => selection
                .counters
                .iter()
                .copied()
                .map(encode_counter_pick)
                .collect(),
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        sacrifices: match choice {
            crate::ManaPaymentChoice::Pay(crate::PaymentSelection { sacrifices, .. })
            | crate::ManaPaymentChoice::Contribute {
                payment: crate::PaymentSelection { sacrifices, .. },
                ..
            }
            | crate::ManaPaymentChoice::AutoPay { sacrifices } => {
                sacrifices.iter().copied().map(encode_object_id).collect()
            }
            crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        special_sources: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => selection
                .special_sources
                .iter()
                .copied()
                .map(encode_entity)
                .collect(),
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => Vec::new(),
        },
        phyrexian_life: match choice {
            crate::ManaPaymentChoice::Pay(selection)
            | crate::ManaPaymentChoice::Contribute {
                payment: selection, ..
            } => selection.phyrexian_life,
            crate::ManaPaymentChoice::AutoPay { .. }
            | crate::ManaPaymentChoice::Replicate { .. }
            | crate::ManaPaymentChoice::Kick
            | crate::ManaPaymentChoice::KickSecond
            | crate::ManaPaymentChoice::Bargain
            | crate::ManaPaymentChoice::Buyback
            | crate::ManaPaymentChoice::Splice { .. }
            | crate::ManaPaymentChoice::PayLife
            | crate::ManaPaymentChoice::Assist { .. }
            | crate::ManaPaymentChoice::Teamwork
            | crate::ManaPaymentChoice::Cancel => 0,
        },
        pay_life: matches!(choice, crate::ManaPaymentChoice::PayLife),
    }
}

pub(super) fn decode_stored_payment(
    value: private::StoredManaPaymentDecision,
) -> Result<crate::ManaPaymentChoice, WireError> {
    if value.source.is_some()
        || value.special_source.is_some()
        || value.sacrifice.is_some()
        || value.floating_unit.is_some()
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "stored.payment.partial",
        ));
    }
    if value.sources.len() > 32 || value.special_sources.len() > 32 {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDomain,
            "stored.payment.sources",
        ));
    }
    let floating_assignments = value
        .floating_assignments
        .into_iter()
        .map(|assignment| vizier_magic::FloatingManaAssignment {
            pick: assignment.pick,
            requirement: vizier_magic::state::CostComponentId(assignment.requirement),
        })
        .collect();
    let sacrifices = value
        .sacrifices
        .into_iter()
        .map(decode_object_id)
        .collect::<Result<Vec<_>, _>>()?;
    let counters = value
        .counters
        .into_iter()
        .map(decode_counter_pick)
        .collect::<Result<Vec<_>, _>>()?;
    match wire::PaymentChoiceKind::try_from(value.choice)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidEnum, "stored.payment.choice"))?
    {
        wire::PaymentChoiceKind::Assist => Ok(crate::ManaPaymentChoice::Assist {
            player: decode_player(required(
                value.assist_player,
                "stored.payment.assist_player",
            )?),
        }),
        wire::PaymentChoiceKind::Contribute => {
            let (sources, triggered_mana) =
                super::activation::decode_payment_sources(value.sources)?;
            Ok(crate::ManaPaymentChoice::Contribute {
                amount: required(value.assist_amount, "stored.payment.assist_amount")?,
                payment: crate::PaymentSelection {
                    sources,
                    triggered_mana,
                    special_sources: value
                        .special_sources
                        .into_iter()
                        .map(decode_entity)
                        .collect::<Result<_, _>>()?,
                    floating: value.floating_units,
                    floating_assignments,
                    sacrifices,
                    counters,
                    phyrexian_life: value.phyrexian_life,
                },
            })
        }
        wire::PaymentChoiceKind::Splice => Ok(crate::ManaPaymentChoice::Splice {
            source: decode_object_id(required(
                value.splice_source,
                "stored.payment.splice_source",
            )?)?,
            ability_ordinal: value.splice_ability_ordinal,
        }),
        wire::PaymentChoiceKind::Teamwork => Ok(crate::ManaPaymentChoice::Teamwork),
        wire::PaymentChoiceKind::Bargain => Ok(crate::ManaPaymentChoice::Bargain),
        wire::PaymentChoiceKind::Kick => Ok(crate::ManaPaymentChoice::Kick),
        wire::PaymentChoiceKind::KickSecond => Ok(crate::ManaPaymentChoice::KickSecond),
        wire::PaymentChoiceKind::Replicate => Ok(crate::ManaPaymentChoice::Replicate {
            ability: vizier_content_magic::AbilityDefId::from_index(required(
                value.replicate_ability,
                "payment.replicate",
            )?),
        }),
        wire::PaymentChoiceKind::Buyback => Ok(crate::ManaPaymentChoice::Buyback),
        wire::PaymentChoiceKind::Pay | wire::PaymentChoiceKind::PayPhyrexianLife => {
            let (sources, triggered_mana) =
                super::activation::decode_payment_sources(value.sources)?;
            Ok(crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                phyrexian_life: value.phyrexian_life,
                sources,
                triggered_mana,
                special_sources: value
                    .special_sources
                    .into_iter()
                    .map(decode_entity)
                    .collect::<Result<_, _>>()?,
                floating: value.floating_units,
                floating_assignments,
                sacrifices,
                counters,
            }))
        }
        wire::PaymentChoiceKind::AutoPay => Ok(crate::ManaPaymentChoice::AutoPay { sacrifices }),
        wire::PaymentChoiceKind::Commit if value.pay_life => Ok(crate::ManaPaymentChoice::PayLife),
        wire::PaymentChoiceKind::Cancel => Ok(crate::ManaPaymentChoice::Cancel),
        wire::PaymentChoiceKind::Unspecified
        | wire::PaymentChoiceKind::Commit
        | wire::PaymentChoiceKind::ActivateSource
        | wire::PaymentChoiceKind::Sacrifice
        | wire::PaymentChoiceKind::SpendFloating => Err(WireError::new(
            super::WireErrorKind::InvalidEnum,
            "stored.payment.choice",
        )),
    }
}
