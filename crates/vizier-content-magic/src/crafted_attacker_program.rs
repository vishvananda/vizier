//! Canonical attack trigger: APNAP nonland sacrifice, then one optional
//! linked creature. The second action reads the post-sacrifice position.

use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    Register, ValueType,
};

use crate::simultaneous_sacrifice::{self, SacrificeDomain, SacrificePair, SacrificeScope};

const CHOOSER: Register = Register::new(0, ValueType::Player);
const FOLLOWUP: ActionKind = ActionKind::OfferCraftedCreatureAttacking;
pub const COMMITTED_SACRIFICES: u16 = 65_521;
pub const OPPONENT_NONLAND: SacrificePair = SacrificePair {
    scope: SacrificeScope::Opponents,
    domains: [SacrificeDomain::Nonland, SacrificeDomain::Absent],
    count: 1,
};

/// The producer binds the stack trigger's real source in normal context.
/// No object supplied by a recipient can redirect the craft-link owner.
#[must_use]
pub fn program() -> Program {
    let mut value = simultaneous_sacrifice::trigger_program(OPPONENT_NONLAND);
    let Some(Operation::Return) = value.operations.pop() else {
        unreachable!("the canonical sacrifice producer ends in Return");
    };
    value.captures.push(CaptureSpec {
        tag: COMMITTED_SACRIFICES,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    value
        .required_capabilities
        .insert(Capability::CoreAction(FOLLOWUP));
    value
        .required_capabilities
        .extend(FOLLOWUP.contract().required_capabilities.iter().copied());
    value.operations.extend([
        Operation::ApplyAction {
            kind: FOLLOWUP,
            inputs: vec![CHOOSER],
            continuation_slot: Some(1),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    value
}

/// Check the complete producer and precise committed-prefix ordering.
#[must_use]
pub fn matches(value: &Program) -> bool {
    *value == program()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_requests_are_verified_and_cannot_be_reordered_or_made_unbounded() {
        let exact = program();
        let verified =
            vizier_rules::verify(&exact, &vizier_rules::NativeRegistry::default()).unwrap();
        assert_eq!(verified.continuation_count, 2);
        let mut swapped = exact.clone();
        let count = swapped.operations.len();
        swapped.operations.swap(count - 2, count - 3);
        assert!(!matches(&swapped));
        let mut changed = exact;
        let Operation::ApplyAction { item_bound, .. } = &mut changed.operations[count - 2] else {
            unreachable!()
        };
        *item_bound += 1;
        assert!(!matches(&changed));
    }
}
