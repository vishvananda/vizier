//! Provoke's optional untap and captured blocking requirement (CR 702.39).
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, DurationKind, LiveRule,
    LiveWindow, ObjectPredicate, Operation, Program, ProgramKind, ProhibitedAct, QueryKind,
    Register, SelectorKind, ValueType,
};

const CONTROLLER: u16 = 0;
const ATTACKER: u16 = 1;
const BLOCKER: u16 = 2;
/// "You" of the optional instruction. The trigger stores the defending
/// player for its target, so the program names its own controller
/// (CR 702.39a).
const YOU: u16 = 3;

pub const REMINDER: &str = "Whenever this creature attacks, you may have target creature defending player controls untap and block it if able.";

/// One optional instruction: declining neither untaps nor creates a
/// requirement. The requirement is the live rule of
/// [`contribution_program`], which the engine asks in each declaration of
/// blockers until the combat ends.
#[must_use]
pub fn resolution_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let accepted = Register::new(3, ValueType::Bool);
    let untapped = Register::new(4, ValueType::Bool);
    let ability = Register::new(5, ValueType::Ability);
    let source = Register::new(6, ValueType::Object);
    let blocker = Register::new(7, ValueType::Object);
    let controller = Register::new(8, ValueType::Target);
    let duration = Register::new(9, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, player, ability, source],
        captures: [
            vec![CaptureSpec {
                tag: YOU,
                kind: CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }],
            captures(),
        ]
        .concat(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: YOU,
                value: player,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: vec![],
                maximum: 2,
            },
            Operation::Choose {
                out: accepted,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: accepted,
                then_operations: vec![
                    Operation::ConstBool {
                        out: untapped,
                        value: false,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::SetObjectTapped,
                        inputs: vec![target, untapped],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Query {
                        out: blocker,
                        kind: QueryKind::TargetObject,
                        inputs: vec![target],
                    },
                    Operation::AsTarget {
                        out: controller,
                        input: player,
                    },
                    Operation::Capture {
                        capture_tag: CONTROLLER,
                        value: controller,
                    },
                    Operation::Capture {
                        capture_tag: ATTACKER,
                        value: source,
                    },
                    Operation::Capture {
                        capture_tag: BLOCKER,
                        value: blocker,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::UntilEndOfCombat,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: vec![],
            },
            Operation::Return,
        ],
    }
}

/// "Blocks that creature if able" (rule 509.1c): the member is the target,
/// and the second captured value is the attacker.
#[must_use]
pub fn contribution_program() -> Program {
    let blocker = Register::new(0, ValueType::Object);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: blocker,
                capture_tag: BLOCKER,
            },
            Operation::EmitProhibition {
                act: ProhibitedAct::Live(LiveRule::BlocksCapturedIfAble, LiveWindow::Lasting),
                predicate: Some(ObjectPredicate::SameObject(0)),
                inputs: vec![blocker],
            },
            Operation::Return,
        ],
    }
}

/// The controller names the creation, the engine reads the attacker as the
/// second value, and the predicate names the blocker.
fn captures() -> Vec<CaptureSpec> {
    [
        (CONTROLLER, ValueType::Target),
        (ATTACKER, ValueType::Object),
        (BLOCKER, ValueType::Object),
    ]
    .into_iter()
    .map(|(tag, value_type)| CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    })
    .collect()
}
