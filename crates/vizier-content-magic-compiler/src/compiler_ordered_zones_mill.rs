/// The captured player is the defender of this specific attacking source.
/// Other event-player mill forms must opt into their own binding contract.
pub(super) fn lower_attacking_defender(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        crate::EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count: count @ crate::NumberExpr::Constant(value),
            recipient: crate::EffectRecipient::TriggerEventPlayer,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    (spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && trigger.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.subject == crate::TriggerSubject::Source
        && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value))
    .then(|| mill_controller_player_program(count))
}

use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, RegionKind, Register,
    ValueType,
};

pub(crate) fn append_mill(
    program: &mut Program,
    registers: &mut crate::compiler_object_set::RegisterAllocator,
    player: Register,
    count: Register,
) {
    let library = registers.next(ValueType::Region);
    let graveyard = registers.next(ValueType::Region);
    program.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ]);
    program.operations.extend([
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(player),
        },
    ]);
    program
        .operations
        .extend(vizier_content_text::top_region_move::move_operations(
            [library, graveyard],
            player,
            count,
            MAXIMUM_BOUNDED_ITEMS,
            Some(player),
            |value_type| registers.next(value_type),
        ));
}

pub(super) fn lower_target_trigger(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        crate::EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count: count @ crate::NumberExpr::Constant(_),
            recipient: crate::EffectRecipient::Target,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    (spec.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
        && trigger.subject == crate::TriggerSubject::Source
        && matches!(
            target.predicate,
            crate::TargetSpecPredicate::Player | crate::TargetSpecPredicate::OpponentPlayer
        )
        && target.minimum == 1
        && target.maximum == 1)
        .then(|| mill_player_program(count, true, ProgramKind::TriggerResolution))
}

pub(super) fn mill_target_player_program(count_value: &crate::NumberExpr) -> Program {
    mill_player_program(count_value, true, ProgramKind::Resolution)
}

pub(super) fn mill_controller_player_program(count_value: &crate::NumberExpr) -> Program {
    mill_player_program(count_value, false, ProgramKind::TriggerResolution)
}

fn mill_player_program(
    count_value: &crate::NumberExpr,
    validate_target: bool,
    kind: ProgramKind,
) -> Program {
    let (amount, twice) = match count_value {
        crate::NumberExpr::Constant(value) => {
            (vizier_content_text::IntegerOperand::Constant(*value), false)
        }
        crate::NumberExpr::Variable(crate::NumberVariable::ChosenX) => {
            (vizier_content_text::IntegerOperand::Parameter, false)
        }
        crate::NumberExpr::Add(left, right)
            if left == right
                && **left == crate::NumberExpr::Variable(crate::NumberVariable::ChosenX) =>
        {
            (vizier_content_text::IntegerOperand::Parameter, true)
        }
        _ => unreachable!("mill grammar admits only a constant, X or twice X"),
    };
    let mut program = vizier_content_text::top_region_move::program(
        amount,
        twice,
        validate_target,
        [
            vizier_rules::RegionKind::Library,
            vizier_rules::RegionKind::Graveyard,
        ],
        true,
    );
    program.kind = kind;
    program
}
