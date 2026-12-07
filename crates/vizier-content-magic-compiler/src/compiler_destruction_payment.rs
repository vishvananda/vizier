//! Lowering for mass destruction whose damage each controller may pay off.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

use crate::PermanentSelector;

/// Lowers mass destruction that then offers each destroyed permanent's
/// controller a generic payment instead of the source's damage. The typed
/// action carries the parsed regeneration clause, damage and payment.
pub(crate) fn destroy_all_then_damage_controllers_unless_paid_program(
    selector: &PermanentSelector,
    regeneration_allowed: bool,
    damage_value: u16,
    payment_value: u32,
) -> Program {
    let kind = ActionKind::PayOrTakeDamageForDestroyedObjects;
    let battlefield = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let regeneration = Register::new(3, ValueType::Bool);
    let damage = Register::new(4, ValueType::Int);
    let payment = Register::new(5, ValueType::Int);
    let (selector, mask_value) = crate::compiler_effects::permanent_selector_ir(selector);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: mask,
                value: mask_value,
            },
            Operation::Select {
                out: objects,
                selector,
                inputs: vec![battlefield, mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstBool {
                out: regeneration,
                value: regeneration_allowed,
            },
            Operation::ConstInt {
                out: damage,
                value: i64::from(damage_value),
            },
            Operation::ConstInt {
                out: payment,
                value: i64::from(payment_value),
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![objects, regeneration, damage, payment],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
