//! One-shot prevention for one chosen source and one locked object recipient.

#[allow(
    clippy::wildcard_imports,
    reason = "this private prevention shard shares its parent's imports"
)]
use super::*;
use vizier_engine::prevention::{DamageAmount, Shield};

pub(super) fn source_matches(captured: &[TypedValue], source: &ObjectReference) -> bool {
    matches!(
        captured,
        [
            TypedValue::Player(_),
            TypedValue::Object(expected),
            TypedValue::Object(ObjectReference::Live(_)),
        ] if expected == source
    )
}

pub(super) fn recipient_matches(captured: &[TypedValue], recipient: &DamageRecipient) -> bool {
    matches!(
        (captured.get(2), recipient),
        (
            Some(TypedValue::Object(ObjectReference::Live(expected))),
            DamageRecipient::Object { object, .. },
        ) if expected == object
    )
}

pub(super) fn prevent_chosen_source_to_target(
    damage: &mut DamageEvent,
    captured: &[TypedValue],
    budget: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let [
        TypedValue::Player(_),
        TypedValue::Object(source),
        TypedValue::Object(ObjectReference::Live(target)),
    ] = captured
    else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let mut shield = Shield::new(budget);
    for assignment in &mut damage.assignments {
        if &assignment.source != source {
            continue;
        }
        if shield.remaining() != CheckedI64::ZERO {
            shield
                .apply(assignment.recipients.iter_mut().filter(|recipient| {
                    matches!(recipient, DamageRecipient::Object { object, .. } if object == target)
                }))
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
        assignment
            .recipients
            .retain(|recipient| recipient.amount() > CheckedI64::ZERO);
    }
    Ok(shield.prevented())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::game) fn chosen_source_prevention_only_covers_the_locked_object_recipient() {
        let source = ObjectId::from_parts(1, 1);
        let other_source = ObjectId::from_parts(2, 1);
        let target = ObjectId::from_parts(3, 1);
        let other_target = ObjectId::from_parts(4, 1);
        let captured = [
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::Live(source)),
            TypedValue::Object(ObjectReference::Live(target)),
        ];
        let mut damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![
                DamageSourceAssignment {
                    source: ObjectReference::Live(source),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![
                        DamageRecipient::Object {
                            object: target,
                            amount: 3_i64.into(),
                        },
                        DamageRecipient::Object {
                            object: other_target,
                            amount: 4_i64.into(),
                        },
                    ],
                    exceptions: crate::state::DamageExceptions::default(),
                },
                DamageSourceAssignment {
                    source: ObjectReference::Live(other_source),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![DamageRecipient::Object {
                        object: target,
                        amount: 5_i64.into(),
                    }],
                    exceptions: crate::state::DamageExceptions::default(),
                },
            ],
            prevention: Vec::new(),
        };

        assert!(source_matches(&captured, &damage.assignments[0].source));
        assert!(recipient_matches(
            &captured,
            &damage.assignments[0].recipients[0]
        ));
        assert!(!recipient_matches(
            &captured,
            &damage.assignments[0].recipients[1]
        ));
        assert_eq!(
            prevent_chosen_source_to_target(&mut damage, &captured, i64::MAX.into())
                .expect("matching damage")
                .get(),
            3
        );
        assert_eq!(damage.assignments[0].recipients.len(), 1);
        assert_eq!(damage.assignments[0].recipients[0].amount().get(), 4);
        assert_eq!(damage.assignments[1].recipients[0].amount().get(), 5);
    }
}
