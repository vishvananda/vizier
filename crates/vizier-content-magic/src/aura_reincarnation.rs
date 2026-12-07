//! One canonical program for a returning Aura's mandatory attachment choice.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, QueryKind, Register,
    SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

#[must_use]
pub fn program(granted_ordinal: u32) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let source = Register::new(1, ValueType::Object);
    let chooser = Register::new(2, ValueType::Player);
    let candidates = Register::new(3, ValueType::ObjectSet);
    let count = Register::new(4, ValueType::Int);
    let chosen = Register::new(5, ValueType::ObjectSet);
    let ordinal = Register::new(6, ValueType::Int);
    let controller = Register::new(7, ValueType::Player);
    let ability = Register::new(8, ValueType::Ability);
    let target = Register::new(9, ValueType::Target);
    let destination = Register::new(10, ValueType::Region);
    let grant = Register::new(11, ValueType::Bool);
    let exile = Register::new(12, ValueType::Bool);
    let owner = Register::new(13, ValueType::Player);
    let graveyard = Register::new(14, ValueType::Region);
    let card = Register::new(15, ValueType::Object);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, source, controller, ability],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: SELECTED_OBJECTS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::ControllerQuery,
            Capability::RegionQuery,
            Capability::OwnerQuery,
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ObjectSelection),
            Capability::CoreAction(ActionKind::RelocateObject),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Query {
                out: chooser,
                kind: QueryKind::Controller,
                inputs: vec![subject],
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsEnchantableByObject,
                inputs: vec![source],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs: vec![chooser, candidates, count],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::LoadCapture {
                capture_tag: SELECTED_OBJECTS_CAPTURE,
                out: chosen,
            },
            Operation::ConstInt {
                out: ordinal,
                value: i64::from(granted_ordinal),
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![source],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: vizier_rules::RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: card,
                kind: QueryKind::ImmediateSuccessorInRegion,
                inputs: vec![source, graveyard],
            },
            Operation::AsTarget {
                out: target,
                input: card,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstBool {
                out: grant,
                value: false,
            },
            Operation::ConstBool {
                out: exile,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::RelocateObject,
                inputs: vec![
                    target,
                    destination,
                    controller,
                    ability,
                    ordinal,
                    grant,
                    exile,
                    source,
                    chosen,
                    chooser,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    crate::attached_player_trigger_programs::bind_controller(&mut program, controller);
    program
}

#[must_use]
pub fn decode(program: &Program) -> Option<u32> {
    let Operation::ConstInt { value, .. } = program.operations.iter().find(|operation| matches!(operation, Operation::ConstInt { out, .. } if *out == Register::new(6, ValueType::Int)))? else {
        return None;
    };
    let ordinal = u32::try_from(*value).ok()?;
    (*program == self::program(ordinal)).then_some(ordinal)
}

#[must_use]
pub fn valid_capture(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [crate::TriggerCapture::ZoneChangePredecessor]
            && trigger.subject == crate::TriggerSubject::AttachedObject
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.from_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.to_zone == Some(crate::AbilityZone::Graveyard)
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|program| decode(program).is_some())
    })
}
