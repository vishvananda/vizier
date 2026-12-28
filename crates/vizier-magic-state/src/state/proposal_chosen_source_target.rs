use crate::state::{DamageEvent, DamageRecipient, GameInt, ObjectReference, TypedValue};

pub(super) fn matches(damage: &DamageEvent, captured: &[TypedValue]) -> bool {
    let [
        TypedValue::Player(_),
        TypedValue::Object(source),
        TypedValue::Object(ObjectReference::Live(target)),
    ] = captured
    else {
        return false;
    };
    damage.assignments.iter().any(|assignment| {
        &assignment.source == source
            && assignment.recipients.iter().any(|recipient| {
                matches!(recipient, DamageRecipient::Object { object, amount }
                    if object == target && *amount > GameInt::ZERO)
            })
    })
}

#[cfg(any(test, feature = "test-support"))]
pub(super) mod tests {
    use super::{DamageEvent, DamageRecipient, ObjectReference, TypedValue, matches};
    use crate::state::DamageSourceAssignment;
    use vizier_core::{ObjectId, PlayerId};

    pub fn preflight_matches_only_damage_from_the_chosen_source_to_the_target() {
        let source = ObjectId::from_parts(1, 1);
        let target = ObjectId::from_parts(2, 1);
        let other = ObjectId::from_parts(3, 1);
        let captured = [
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::Live(source)),
            TypedValue::Object(ObjectReference::Live(target)),
        ];
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![
                DamageSourceAssignment {
                    source: ObjectReference::Live(source),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![DamageRecipient::Object {
                        object: target,
                        amount: 2_i64.into(),
                    }],
                    exceptions: crate::state::DamageExceptions::default(),
                },
                DamageSourceAssignment {
                    source: ObjectReference::Live(other),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![DamageRecipient::Object {
                        object: target,
                        amount: 2_i64.into(),
                    }],
                    exceptions: crate::state::DamageExceptions::default(),
                },
            ],
            prevention: Vec::new(),
        };

        assert!(matches(&damage, &captured));
        let other_target = [
            captured[0].clone(),
            captured[1].clone(),
            TypedValue::Object(ObjectReference::Live(other)),
        ];
        assert!(!matches(&damage, &other_target));
    }
}
