//! Recognize a complete staged hand movement before scheduling its restock.

use std::collections::BTreeSet;

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, HandShufflePlayers, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, Operation, OperationIr, Program, ProgramIr, ProgramKind, Register,
    ValueType, hand_shuffle_players,
};

/// A standalone hand movement whose committed receipt determines the later draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandRestockPlan {
    Shuffle(HandShufflePlayers),
    DiscardControllerHand { bonus_draws: u16 },
}

/// Restrict the additive operand to the supported per-instruction item domain.
/// Applied at resolution, the committed discard count plus the bonus must also
/// remain within the available draw work and item bounds.
#[must_use]
pub fn hand_restock_plan(program: &Program) -> Option<HandRestockPlan> {
    if let Some(scope) = hand_shuffle_players(program) {
        return Some(HandRestockPlan::Shuffle(scope));
    }
    let bonus_draws = discard_restock_bonus(program)?;
    Some(HandRestockPlan::DiscardControllerHand { bonus_draws })
}

/// The optional `DiscardHand` invocation is valid only in the complete staged plan.
pub(crate) fn discard_restock_bonus<Q, C>(program: &ProgramIr<Q, ActionKind, C>) -> Option<u16> {
    if !is_resolution(program.kind) || !program.captures.is_empty() {
        return None;
    }
    let [controller] = program.parameters.as_slice() else {
        return None;
    };
    let [
        OperationIr::ConstInt { out: bonus, value },
        OperationIr::ApplyAction {
            kind: ActionKind::DiscardHand,
            inputs,
            continuation_slot: None,
            item_bound,
        },
        OperationIr::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let bonus_draws = u16::try_from(*value).ok()?;
    (controller.value_type == ValueType::Player
        && bonus.value_type == ValueType::Int
        && controller.index != bonus.index
        && inputs.as_slice() == [*controller, *bonus]
        && *item_bound == MAXIMUM_BOUNDED_ITEMS
        && bonus_draws <= MAXIMUM_BOUNDED_ITEMS
        && program.required_capabilities.len() == 2
        && program
            .required_capabilities
            .contains(&Capability::DrawProposal)
        && program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::DiscardHand)))
    .then_some(bonus_draws)
}

/// Describe receipt-based discard and draw using the optional operand on the
/// singular hand action. Runtime admission still requires exact staged support
/// for this invocation, rather than treating it as ordinary hand discard.
#[must_use]
pub fn hand_discard_restock_program(kind: ProgramKind, bonus_draws: u16) -> Option<Program> {
    if !is_resolution(kind) || bonus_draws > MAXIMUM_BOUNDED_ITEMS {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let bonus = Register::new(1, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::DiscardHand),
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: bonus,
                value: i64::from(bonus_draws),
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                inputs: vec![controller, bonus],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

fn is_resolution(kind: ProgramKind) -> bool {
    matches!(
        kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifier_checks_the_optional_tail_without_changing_ordinary_discard() {
        let native = crate::NativeRegistry::default();
        let program = hand_discard_restock_program(ProgramKind::Resolution, 1).unwrap();
        assert!(crate::verify(&program, &native).is_ok());

        let mut negative = program.clone();
        let Operation::ConstInt { value, .. } = &mut negative.operations[0] else {
            unreachable!()
        };
        *value = -1;
        assert_eq!(
            crate::verify(&negative, &native).unwrap_err().kind,
            crate::VerificationErrorKind::InvalidSemanticValue,
        );

        let mut ordinary = program;
        ordinary.operations.remove(0);
        let Operation::ApplyAction { inputs, .. } = &mut ordinary.operations[0] else {
            unreachable!()
        };
        inputs.pop();
        ordinary
            .required_capabilities
            .remove(&Capability::DrawProposal);
        assert!(crate::verify(&ordinary, &native).is_ok());
        assert_eq!(hand_restock_plan(&ordinary), None);
    }

    #[test]
    fn staged_discard_requires_a_bounded_bonus_and_the_exact_controller() {
        let program = hand_discard_restock_program(ProgramKind::Resolution, 1).unwrap();
        assert_eq!(
            hand_restock_plan(&program),
            Some(HandRestockPlan::DiscardControllerHand { bonus_draws: 1 })
        );
        assert_eq!(hand_shuffle_players(&program), None);
        assert_eq!(
            hand_discard_restock_program(ProgramKind::Resolution, MAXIMUM_BOUNDED_ITEMS + 1),
            None
        );

        let mut invalid = program.clone();
        let Operation::ConstInt { value, .. } = &mut invalid.operations[0] else {
            unreachable!()
        };
        *value = -1;
        assert_eq!(hand_restock_plan(&invalid), None);

        let mut ordinary = program.clone();
        let Operation::ApplyAction { inputs, .. } = &mut ordinary.operations[1] else {
            unreachable!()
        };
        inputs.pop();
        assert_eq!(hand_restock_plan(&ordinary), None);

        let mut wrong_controller = program.clone();
        let Operation::ApplyAction { inputs, .. } = &mut wrong_controller.operations[1] else {
            unreachable!()
        };
        inputs[0] = Register::new(9, ValueType::Player);
        assert_eq!(hand_restock_plan(&wrong_controller), None);

        let mut unbounded = program.clone();
        let Operation::ApplyAction { item_bound, .. } = &mut unbounded.operations[1] else {
            unreachable!()
        };
        *item_bound = MAXIMUM_BOUNDED_ITEMS + 1;
        assert_eq!(hand_restock_plan(&unbounded), None);

        let mut side_effect = program;
        side_effect.operations.insert(
            0,
            Operation::ConstInt {
                out: Register::new(4, ValueType::Int),
                value: 20,
            },
        );
        assert_eq!(hand_restock_plan(&side_effect), None);
    }
}
