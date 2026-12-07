//! Composition for a power-bounded destroy spell followed by a keyword action.

use crate::{
    AbilityAst, AbilityKind, EffectPlayer, EffectRecipient, EffectSpec, PermanentType,
    ResolutionNumberExpression, SpellEffectSpec, TargetSpecComparison, TargetSpecNumericValue,
    TargetSpecObjectRole, TargetSpecPredicate, TokenSpec, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind,
    Register, ValueType,
};

const LINKED_SYNTAX: &str = "spell.power_destroy_then_rider";

pub(super) fn append_rider(
    primary: AbilityAst,
    rider: &AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mechanic = rider_mechanic(rider)?;
    if !supported_primary(&primary) {
        return None;
    }
    let AbilityAst::SpellEffects(mut primary) = primary else {
        return None;
    };
    let AbilityAst::SpellEffects(rider) = rider else {
        return None;
    };
    primary.effects.extend(rider.effects.iter().cloned());
    Some((AbilityAst::SpellEffects(primary), LINKED_SYNTAX, mechanic))
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        },
        EffectSpec::ReorderRegionTop {
            count,
            destination:
                Some(ZoneMoveDestination::PlayerRegion {
                    region: RegionKind::Library,
                    player: EffectPlayer::AbilityController,
                    placement: ZoneMovePlacement::Bottom,
                }),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if *count == 0 || *count > MAXIMUM_BOUNDED_ITEMS {
        return None;
    }
    if !is_power_creature_target(&spec.targets[0].predicate) {
        return None;
    }

    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let regeneration = Register::new(2, ValueType::Bool);
    let library = Register::new(3, ValueType::Region);
    let amount = Register::new(4, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::CoreAction(ActionKind::InspectLibraryTop),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: regeneration,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(*count),
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs: vec![controller, controller, amount],
                continuation_slot: None,
                item_bound: *count,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, amount, library],
                continuation_slot: Some(0),
                item_bound: *count,
            },
            Operation::Return,
        ],
    })
}

fn supported_primary(ast: &AbilityAst) -> bool {
    let AbilityAst::SpellEffects(spec) = ast else {
        return false;
    };
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            ..
        }]
    ) && spec.targets.len() == 1
        && is_power_creature_target(&spec.targets[0].predicate)
}

fn is_power_creature_target(predicate: &TargetSpecPredicate) -> bool {
    matches!(predicate,
        TargetSpecPredicate::ObjectNumericComparison(comparison)
            if comparison.role == TargetSpecObjectRole::Permanent
                && comparison.required_types == [PermanentType::Creature]
                && comparison.value == TargetSpecNumericValue::Power
                && comparison.comparison == TargetSpecComparison::GreaterThanOrEqual
    )
}

fn supported_rider(spec: &SpellEffectSpec) -> bool {
    match spec.effects.as_slice() {
        [
            EffectSpec::CreateToken {
                count: ResolutionNumberExpression::Constant(1),
                token,
            },
        ] => is_clue(token),
        [
            EffectSpec::ReorderRegionTop {
                count,
                destination:
                    Some(ZoneMoveDestination::PlayerRegion {
                        region: RegionKind::Library,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Bottom,
                    }),
            },
        ] => *count > 0 && *count <= MAXIMUM_BOUNDED_ITEMS,
        _ => false,
    }
}

fn is_clue(token: &TokenSpec) -> bool {
    token.permanent_types == [PermanentType::Artifact] && token.subtypes == ["Clue"]
}

fn rider_mechanic(ast: &AbilityAst) -> Option<&'static str> {
    let AbilityAst::SpellEffects(spec) = ast else {
        return None;
    };
    if !supported_rider(spec) {
        return None;
    }
    match spec.effects.as_slice() {
        [EffectSpec::CreateToken { .. }] => Some("object.power_destroy_then_investigate"),
        [EffectSpec::ReorderRegionTop { .. }] => Some("zone.power_destroy_then_scry"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "compiler_power_destroy_riders_tests.rs"]
pub(crate) mod tests;
