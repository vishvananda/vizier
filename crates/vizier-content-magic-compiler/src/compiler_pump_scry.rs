//! Compose an existing temporary targeted pump with a controller scry.
use crate::{
    AbilityAst, AbilitySpec, EffectPlayer, EffectSpec, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, RegionKind, Register, ValueType};

pub(super) fn pump_keyword_then_scry(
    pump: AbilityAst,
    count: u16,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut spell) = pump else {
        return None;
    };
    if !matches!(
        spell.effects.as_slice(),
        [EffectSpec::Pump { .. }, EffectSpec::GrantKeyword { .. }]
    ) {
        return None;
    }
    spell
        .effects
        .push(crate::compiler_ordered_zones::scry_effect(count));
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.pump_keyword_then_scry",
        "continuous.pump_keyword_then_scry",
    ))
}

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
