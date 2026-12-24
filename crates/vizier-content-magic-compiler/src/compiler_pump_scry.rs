//! Compose an existing temporary targeted pump with a controller scry.
use crate::{AbilitySpec, EffectPlayer, EffectSpec, ZoneMoveDestination, ZoneMovePlacement};
use vizier_rules::{ActionKind, Capability, Operation, Program, RegionKind, Register, ValueType};

fn base(spec: &AbilitySpec) -> Option<(AbilitySpec, u16)> {
    let [
        EffectSpec::Pump { .. },
        EffectSpec::GrantKeyword { .. },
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
    if *count == 0 {
        return None;
    }
    let mut base = spec.clone();
    base.effects.pop();
    Some((base, *count))
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let (base, _) = base(spec)?;
    Some(crate::compiler_continuous_effect::contributions(&base))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (base, count) = base(spec)?;
    let mut program = crate::compiler_continuous_effect::combined_pump_keyword_resolution(&base)?;
    // The base's fixed capture layout reserves registers through six.
    let controller = Register::new(7, ValueType::Player);
    let library = Register::new(8, ValueType::Region);
    let amount = Register::new(9, ValueType::Int);
    if program.parameters.len() != 2 {
        return None;
    }
    program.parameters.push(controller);
    program.required_capabilities.extend([
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::ReorderRegionTop),
    ]);
    program.operations.pop();
    program.operations.extend([
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(controller),
        },
        Operation::ConstInt {
            out: amount,
            value: i64::from(count),
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: vec![controller, library, amount, library],
            continuation_slot: Some(1),
            item_bound: count,
        },
        Operation::Return,
    ]);
    Some(program)
}
