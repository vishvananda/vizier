//! Source tap and source-bounded control after an unavailable upkeep payment.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, PermanentType, ResolutionPaymentCost,
    ResolutionPaymentDefinition, ResolutionPaymentOutcome, SubtypeId, TriggerPlayer,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

static PROGRAM: LazyLock<Program> = LazyLock::new(program);

#[must_use]
pub fn matches(program: &Program) -> bool {
    program == &*PROGRAM
}

pub fn sacrifice_cost(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(u16, SubtypeId)> {
    let ResolutionPaymentDefinition {
        cost:
            ResolutionPaymentCost::MoveSelectedPermanents {
                mandatory: true,
                destination: AbilityZone::Graveyard,
                selection,
                quantity_variable: 0,
                minimum,
                maximum,
                exact_source_counter: None,
            },
        payer: TriggerPlayer::AbilityController,
        effect_on: ResolutionPaymentOutcome::Declined,
        preparation_program: None,
        alternate_program: None,
    } = ability.resolution_payment.as_deref()?
    else {
        return None;
    };
    let [subtype] = selection.required_subtypes.as_slice() else {
        return None;
    };
    let land = catalog
        .registries
        .card_types
        .id_for(PermanentType::Land.oracle_name())?;
    (*minimum > 0
        && minimum == maximum
        && selection.card_types == [land]
        && selection.controller == Some(TriggerPlayer::AbilityController)
        && selection.excluded_keywords.is_empty()
        && selection.color.is_none()
        && selection.tapped.is_none()
        && selection.creator.is_none()
        && selection.object.is_none())
    .then_some((*minimum, *subtype))
}

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let transfer = Register::new(2, ValueType::Bool);
    let creature = Register::new(3, ValueType::Target);
    let opponent = Register::new(4, ValueType::Target);
    let source_target = Register::new(5, ValueType::Target);
    let tapped = Register::new(6, ValueType::Bool);
    let duration = Register::new(7, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability, transfer, creature, opponent],
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Target,
            },
        ],
        operations: vec![
            Operation::If {
                condition: transfer,
                then_operations: vec![
                    Operation::Capture {
                        capture_tag: 0,
                        value: creature,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: opponent,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::WhileSource,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: vec![
                    Operation::AsTarget {
                        out: source_target,
                        input: source,
                    },
                    Operation::ConstBool {
                        out: tapped,
                        value: true,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTapped,
                        inputs: vec![source_target, tapped],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}
