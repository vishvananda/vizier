use crate::state::{DamageEvent, DamageRecipient, GameInt, ObjectReference, TypedValue};

pub(super) fn matches(damage: &DamageEvent, captured: &[TypedValue]) -> bool {
    let [
        TypedValue::Player(_),
        TypedValue::Object(ObjectReference::Live(attached)),
        TypedValue::Player(_) | TypedValue::Object(ObjectReference::Live(_)),
    ] = captured
    else {
        return false;
    };
    damage.assignments.iter().any(|assignment| {
        assignment.recipients.iter().any(|recipient| {
            matches!(recipient, DamageRecipient::Object { object, amount }
                if object == attached && *amount > GameInt::ZERO)
        })
    })
}

#[cfg(any(test, feature = "test-support"))]
pub(super) mod tests {
    use super::{DamageEvent, DamageRecipient, ObjectReference, TypedValue, matches};
    use crate::state::DamageSourceAssignment;
    use vizier_core::{ObjectId, PlayerId};

    pub fn preflight_matches_damage_to_the_attached_object_for_either_target_kind() {
        let attached = ObjectId::from_parts(1, 1);
        let source = ObjectId::from_parts(2, 1);
        let target = ObjectId::from_parts(3, 1);
        let make_damage = |object| DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object,
                    amount: 1_i64.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let captured = [
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::Live(attached)),
            TypedValue::Player(PlayerId(2)),
        ];
        assert!(matches(&make_damage(attached), &captured));
        assert!(!matches(&make_damage(target), &captured));
    }
}
