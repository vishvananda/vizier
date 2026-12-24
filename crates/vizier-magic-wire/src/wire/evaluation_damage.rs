//! Typed pending damage operands and completed result facts.

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::evaluation::{bounded_items, index16, invalid};
use super::super::{WireError, decode_target, encode_target, required};
use crate::state::{DamageInstruction, DamageOutcome, DamageRecipientOutcome};

#[path = "evaluation_damage_progress.rs"]
mod progress;

pub(super) fn encode(value: &DamageInstruction) -> private::EvaluationDamage {
    let DamageInstruction {
        targets,
        result,
        progress: pending,
    } = value;
    let mut encoded = encode_batch(targets);
    encoded.result = result.map(u32::from);
    encoded.progress = pending.as_deref().map(progress::encode);
    encoded
}

pub(in crate::wire) fn encode_batch(
    targets: &[(crate::state::TargetRef, i64)],
) -> private::EvaluationDamage {
    private::EvaluationDamage {
        targets: targets
            .iter()
            .map(|(target, amount)| private::EvaluationDamageTarget {
                target: Some(encode_target(target)),
                amount: *amount,
            })
            .collect(),
        result: None,
        progress: None,
    }
}

pub(in crate::wire) fn decode(
    value: private::EvaluationDamage,
) -> Result<DamageInstruction, WireError> {
    if value.targets.is_empty() || value.targets.len() > usize::from(u16::MAX) {
        return Err(invalid());
    }
    Ok(DamageInstruction {
        targets: value
            .targets
            .into_iter()
            .map(|value| {
                Ok((
                    decode_target(required(value.target, "evaluation.damage.target")?)?,
                    value.amount,
                ))
            })
            .collect::<Result<_, WireError>>()?,
        result: value.result.map(index16).transpose()?,
        progress: value
            .progress
            .map(progress::decode)
            .transpose()?
            .map(Box::new),
    })
}

pub(in crate::wire) fn encode_outcome(value: &DamageOutcome) -> private::EvaluationDamageOutcome {
    let DamageOutcome { total, recipients } = value;
    private::EvaluationDamageOutcome {
        total: *total,
        recipients: recipients
            .iter()
            .map(
                |DamageRecipientOutcome {
                     target,
                     amount,
                     bound,
                     excess,
                 }| private::EvaluationDamageRecipient {
                    target: Some(encode_target(target)),
                    amount: *amount,
                    bound: *bound,
                    excess: *excess,
                },
            )
            .collect(),
    }
}

pub(in crate::wire) fn decode_outcome(
    value: private::EvaluationDamageOutcome,
) -> Result<DamageOutcome, WireError> {
    bounded_items(value.recipients.len())?;
    let recipients = value
        .recipients
        .into_iter()
        .map(|value| {
            if value.amount < 0 || value.excess < 0 || value.excess > value.amount {
                return Err(invalid());
            }
            Ok(DamageRecipientOutcome {
                target: decode_target(required(value.target, "evaluation.damage.recipient")?)?,
                amount: value.amount,
                bound: value.bound,
                excess: value.excess,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut total = 0i64;
    for (index, recipient) in recipients.iter().enumerate() {
        if recipients[..index]
            .iter()
            .any(|other| other.target == recipient.target)
        {
            return Err(invalid());
        }
        total = total.checked_add(recipient.amount).ok_or_else(invalid)?;
    }
    if total != value.total || value.total < 0 {
        return Err(invalid());
    }
    Ok(DamageOutcome { total, recipients })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::TargetRef;
    use vizier_core::PlayerId;

    #[test]
    fn damage_requests_and_results_require_bounded_typed_facts() {
        let request = DamageInstruction {
            targets: vec![(TargetRef::Player(PlayerId(1)), 4)],
            result: Some(9),
            progress: None,
        };
        assert_eq!(decode(encode(&request)).unwrap(), request);
        for field in 0..4 {
            let mut malformed = encode(&request);
            match field {
                0 => malformed.targets.clear(),
                1 => malformed.targets[0].target = None,
                2 => malformed.result = Some(u32::MAX),
                3 => malformed
                    .targets
                    .resize(usize::from(u16::MAX) + 1, malformed.targets[0]),
                _ => unreachable!(),
            }
            assert!(decode(malformed).is_err(), "damage request field {field}");
        }
        let outcome = DamageOutcome {
            total: 3,
            recipients: vec![DamageRecipientOutcome {
                target: TargetRef::Player(PlayerId(1)),
                amount: 3,
                bound: 2,
                excess: 1,
            }],
        };
        assert_eq!(decode_outcome(encode_outcome(&outcome)).unwrap(), outcome);
        for field in 0..6 {
            let mut malformed = encode_outcome(&outcome);
            match field {
                0 => malformed.total = 4,
                1 => malformed.recipients[0].amount = -1,
                2 => malformed.recipients[0].target = None,
                3 => malformed.recipients.push(malformed.recipients[0]),
                4 => malformed.recipients.clear(),
                5 => malformed.recipients[0].excess = 4,
                _ => unreachable!(),
            }
            assert!(
                decode_outcome(malformed).is_err(),
                "damage result field {field}"
            );
        }
    }
}
