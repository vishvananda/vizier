//! Typed lowering for object destruction guarded by a payment choice.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::{
    AbilityKind, DestructionPaymentPayer, DestructionPaymentSelection, EffectRecipient, EffectSpec,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::PaymentProtectedDestruction {
        selection,
        regeneration_allowed,
        payer,
        mana,
        life,
    } = effect
    else {
        return None;
    };
    if *life == 0 && *mana == 0 {
        return None;
    }
    let (parameters, mut registers, mut operations, objects) = match (kind, selection) {
        (
            AbilityKind::Triggered,
            DestructionPaymentSelection::Recipient(EffectRecipient::AttachedObject),
        ) => {
            let object = Register::new(0, ValueType::Object);
            let objects = Register::new(1, ValueType::ObjectSet);
            (
                vec![object],
                crate::compiler_object_set::RegisterAllocator::after(objects),
                vec![Operation::AsObjectSet {
                    out: objects,
                    input: object,
                }],
                objects,
            )
        }
        (AbilityKind::Spell, DestructionPaymentSelection::Set(selector)) => {
            let mut registers = crate::compiler_object_set::RegisterAllocator::after(
                Register::new(0, ValueType::Unit),
            );
            let (operations, objects) =
                crate::compiler_object_set::select_objects(selector, None, None, &mut registers)?;
            (Vec::new(), registers, operations, objects)
        }
        _ => return None,
    };
    let regeneration_register = registers.next(ValueType::Bool);
    let payer_register = registers.next(ValueType::Int);
    let mana_register = registers.next(ValueType::Int);
    let life_register = registers.next(ValueType::Int);
    operations.extend([
        Operation::ConstBool {
            out: regeneration_register,
            value: *regeneration_allowed,
        },
        Operation::ConstInt {
            out: payer_register,
            value: match payer {
                DestructionPaymentPayer::ObservedPlayer => 1,
                DestructionPaymentPayer::AnyPlayer => 2,
            },
        },
        Operation::ConstInt {
            out: mana_register,
            value: i64::from(*mana),
        },
        Operation::ConstInt {
            out: life_register,
            value: i64::from(*life),
        },
        Operation::ApplyAction {
            kind: ActionKind::DestructionPayment,
            inputs: vec![
                objects,
                regeneration_register,
                payer_register,
                mana_register,
                life_register,
            ],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let mut required_capabilities = BTreeSet::from([
        Capability::CostPayment,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::DestructionPayment),
    ]);
    if matches!(selection, DestructionPaymentSelection::Set(_)) {
        required_capabilities.extend([Capability::CandidateSelection, Capability::RegionQuery]);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Spell => ProgramKind::Resolution,
            AbilityKind::Activated | AbilityKind::Static => return None,
        },
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}
