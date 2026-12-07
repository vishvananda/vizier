use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, ProposalKind, RegionKind, Register, ValueType,
};

use crate::ability_spec::{AbilitySpec, EffectPlayer, EffectRecipient, EffectSpec, spell_effects};
use crate::{AbilityAst, AbilityKind, NumberExpr, ZoneMoveDestination, ZoneMovePlacement};

#[path = "compiler_scry_attack.rs"]
mod attack;
#[cfg(test)]
#[path = "compiler_scry_entry.rs"]
mod entry;
#[cfg(feature = "oracle-grammar")]
pub(crate) use attack::{attack_scry, source_attack};

#[cfg(test)]
#[path = "compiler_scry_tests.rs"]
pub(super) mod tests;

#[path = "compiler_scry/activated_draw.rs"]
mod activated_draw;
#[cfg(feature = "oracle-grammar")]
pub(crate) use activated_draw::draw_then_scry;

pub(crate) fn scry_effect(count: u16) -> EffectSpec {
    EffectSpec::ReorderRegionTop {
        count,
        destination: Some(ZoneMoveDestination::PlayerRegion {
            region: RegionKind::Library,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Bottom,
        }),
    }
}

pub(crate) fn spell(count: u16, draw: bool) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = Vec::new();
    if draw {
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        }));
    }
    effects.push(scry_effect(count));
    (
        spell_effects(Vec::new(), effects, None),
        if draw {
            "spell.draw_then_scry"
        } else {
            "spell.scry"
        },
        if draw {
            "zone.draw_then_scry"
        } else {
            "zone.scry"
        },
    )
}

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    let (draw, count) = match spec.effects.as_slice() {
        [scry] => (false, scry_count(scry)?),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            }),
            scry,
        ] if matches!(spec.kind, AbilityKind::Spell | AbilityKind::Activated) => {
            (true, scry_count(scry)?)
        }
        _ => return None,
    };
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let count_register = Register::new(2, ValueType::Int);
    let draw_register = Register::new(3, ValueType::Int);
    let mut operations = Vec::new();
    if draw {
        operations.extend([
            Operation::ConstInt {
                out: draw_register,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, draw_register],
            },
        ]);
    }
    let mut required_capabilities = BTreeSet::new();
    if draw {
        required_capabilities.insert(Capability::DrawProposal);
    }
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered
            && spec.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == crate::TriggerEventKind::ZoneChange
                    && trigger.subject == crate::TriggerSubject::Source
                    && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
            }) {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities,
        operations,
    };
    append_scry(
        &mut program,
        controller,
        [library, count_register],
        count,
        0,
    );
    program.operations.push(Operation::Return);
    Some(program)
}

pub(crate) fn append_scry(
    program: &mut Program,
    controller: Register,
    scratch: [Register; 2],
    count: u16,
    continuation_slot: u16,
) {
    let [library, amount] = scratch;
    program.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::ReorderRegionTop),
    ]);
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
            continuation_slot: Some(continuation_slot),
            item_bound: count,
        },
    ]);
}

pub(crate) fn scry_count(effect: &EffectSpec) -> Option<u16> {
    let EffectSpec::ReorderRegionTop {
        count,
        destination:
            Some(ZoneMoveDestination::PlayerRegion {
                region: RegionKind::Library,
                player: EffectPlayer::AbilityController,
                placement: ZoneMovePlacement::Bottom,
            }),
    } = effect
    else {
        return None;
    };
    (1..=MAXIMUM_BOUNDED_ITEMS)
        .contains(count)
        .then_some(*count)
}
