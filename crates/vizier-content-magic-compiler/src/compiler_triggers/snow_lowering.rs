//! Lowerings shared by snow-dependent step triggers.

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

pub(super) fn controlled_snow_land_damage_program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]),
        operations: vec![
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledSnowLandCount,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_trigger_player_change(effect: &crate::TriggerEffect) -> Program {
    match effect {
        crate::TriggerEffect::MayAddManaForSnowLand {
            color,
            normal_amount,
            snow_amount,
        } => crate::compiler_triggers::snow_mana::program(*color, *normal_amount, *snow_amount),
        crate::TriggerEffect::DealDamageEqualToControlledSnowLands { .. } => {
            controlled_snow_land_damage_program()
        }
        _ => unreachable!("snow lowering received a non-snow trigger effect"),
    }
}
