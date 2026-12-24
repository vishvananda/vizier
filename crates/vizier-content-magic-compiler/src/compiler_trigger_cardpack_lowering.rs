//! Reusable trigger programs introduced by the combined card packets.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

pub(crate) fn lower_effect(effect: &crate::EffectSpec) -> Option<Program> {
    if matches!(effect, crate::EffectSpec::RelocateTokensCreatedBySource) {
        return Some(crate::compiler_triggers::lowering::exile_tokens_created_by_source_program());
    }
    if matches!(effect, crate::EffectSpec::ForceSourceToBeSacrificed) {
        return Some(crate::compiler_triggers::lowering::sacrifice_source_program());
    }
    let (permanent_type, count, damage, batch) = match effect {
        crate::EffectSpec::AnyPlayerMaySacrificePermanentsOrTakeDamage {
            permanent_type,
            count,
            damage,
        } => (*permanent_type, *count, *damage, None),
        crate::EffectSpec::BatchOptionalSacrificeOrDamage {
            permanent_type,
            count,
            damage,
            opponents_only,
            sacrifice_source,
        } => (
            *permanent_type,
            *count,
            *damage,
            Some((*opponents_only, *sacrifice_source)),
        ),
        _ => return None,
    };
    Some(optional_sacrifice_or_damage_program(
        permanent_type,
        count,
        damage,
        batch,
    ))
}

pub(crate) fn optional_sacrifice_or_damage_program(
    permanent_type: crate::PermanentType,
    count: u16,
    damage: i64,
    batch: Option<(bool, bool)>,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let battlefield = Register::new(1, ValueType::Region);
    let type_mask = Register::new(2, ValueType::Int);
    let candidates = Register::new(3, ValueType::ObjectSet);
    let count_register = Register::new(4, ValueType::Int);
    let damage_register = Register::new(5, ValueType::Int);
    let damage_only = batch.is_some() && count == 0;
    let mut operations = if damage_only {
        // The shared action requires an object set, which it ignores at zero
        // sacrifice count. Bind the source without scanning the battlefield.
        vec![Operation::AsObjectSet {
            out: candidates,
            input: source,
        }]
    } else {
        vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: type_mask,
                value: i64::from(permanent_type.runtime_bit()),
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, type_mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
        ]
    };
    operations.extend([
        Operation::ConstInt {
            out: count_register,
            value: i64::from(count),
        },
        Operation::ConstInt {
            out: damage_register,
            value: damage,
        },
    ]);
    let mut inputs = vec![source, candidates, count_register, damage_register];
    let action = if let Some((opponents_only, sacrifice_source)) = batch {
        let scope = Register::new(6, ValueType::Bool);
        let follow_up = Register::new(7, ValueType::Bool);
        operations.extend([
            Operation::ConstBool {
                out: scope,
                value: opponents_only,
            },
            Operation::ConstBool {
                out: follow_up,
                value: sacrifice_source,
            },
        ]);
        inputs.extend([scope, follow_up]);
        ActionKind::BatchOptionalSacrificeOrDamage
    } else {
        ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage
    };
    operations.extend([
        Operation::ApplyAction {
            kind: action,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    let mut required_capabilities =
        BTreeSet::from([Capability::PlayerDecision, Capability::CoreAction(action)]);
    if !damage_only {
        required_capabilities.extend([Capability::CandidateSelection, Capability::RegionQuery]);
    }
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

pub(crate) fn active_player_characteristic_damage_program(
    selector: vizier_content_magic::CharacteristicCount,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let selector_register = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]),
        operations: vec![
            Operation::Query {
                out: player,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::ConstInt {
                out: selector_register,
                value: selector.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector_register],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}
