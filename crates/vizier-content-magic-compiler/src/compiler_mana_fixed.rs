//! Fixed heterogeneous mana outputs use the same resource action as uniform mana.

use crate::ManaColor;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(outputs: &[ManaColor], mana_ability: bool) -> Option<Program> {
    if outputs.is_empty() || outputs.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let mut operations = Vec::new();
    for (index, color) in outputs.iter().enumerate() {
        let base = u16::try_from(index).ok()?.checked_mul(2)?.checked_add(1)?;
        let kind = Register::new(base, ValueType::Int);
        let amount = Register::new(base.checked_add(1)?, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: kind,
                value: *color as i64,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if mana_ability {
            ProgramKind::ActivatedCost
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::AddResource)].into(),
        operations,
    })
}
