//! Canonical Magic creature-type choice and replacement contribution.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ContributionKind, DecisionKind, DurationKind,
    Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

fn captures(attached_subject: bool) -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: 0,
            kind: if attached_subject {
                CaptureKind::LockedTarget
            } else {
                CaptureKind::SourceAtCreation
            },
            value_type: ValueType::Object,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Subtype,
        },
    ]
}

#[must_use]
pub fn resolution() -> Program {
    resolution_program(false)
}

/// Resolve the attachment once, including the source's last known attachment,
/// then use the ordinary captured-object creature-type contribution.
#[must_use]
pub fn attached_resolution() -> Program {
    resolution_program(true)
}

fn resolution_program(attached_subject: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let options = Register::new(3, ValueType::DecisionOptionSet);
    let subtype = Register::new(4, ValueType::Subtype);
    let duration = Register::new(5, ValueType::Duration);
    let attached = Register::new(8, ValueType::Object);
    let mut operations = vec![
        Operation::Select {
            out: options,
            selector: SelectorKind::CreatureTypeOptions,
            inputs: vec![],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Choose {
            out: subtype,
            player,
            options,
            kind: DecisionKind::CreatureType,
            continuation_slot: 0,
            maximum: 1,
        },
    ];
    let creation = vec![
        Operation::Capture {
            capture_tag: 0,
            value: if attached_subject { attached } else { source },
        },
        Operation::Capture {
            capture_tag: 1,
            value: subtype,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
    ];
    if attached_subject {
        let relation = Register::new(6, ValueType::Int);
        let objects = Register::new(7, ValueType::ObjectSet);
        operations.extend([
            Operation::ConstInt {
                out: relation,
                value: vizier_rules::ObjectRelationKind::Attachment.runtime_tag(),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: 1,
            },
            Operation::ForEach {
                collection: objects,
                item: attached,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: creation,
            },
        ]);
    } else {
        operations.extend(creation);
    }
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, player, ability],
        captures: captures(attached_subject),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    }
}

#[must_use]
pub fn contribution() -> Program {
    contribution_program(false)
}

#[must_use]
pub fn attached_contribution() -> Program {
    contribution_program(true)
}

fn contribution_program(attached_subject: bool) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: captures(attached_subject),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::SetCreatureType,
                inputs: vec![],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode(program: &Program) -> Option<crate::StaticOperation> {
    if *program == contribution() || *program == attached_contribution() {
        return Some(crate::StaticOperation::SetCapturedCreatureType {
            target_capture: 0,
            subtype_capture: 1,
        });
    }
    chosen_on_recipient(program)
}

/// One captured recipient takes the creature type or the basic land type that
/// its creation captured with it.
fn chosen_on_recipient(program: &Program) -> Option<crate::StaticOperation> {
    let [recipient, value] = program.captures.as_slice() else {
        return None;
    };
    let [
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.required_capabilities.is_empty()
        || !inputs.is_empty()
        || !crate::static_program::valid_object_capture(*recipient)
        || value.kind != CaptureKind::ChosenValue
    {
        return None;
    }
    if *kind == ContributionKind::SetCreatureType && value.value_type == ValueType::Subtype {
        return Some(crate::StaticOperation::SetCapturedCreatureType {
            target_capture: recipient.tag,
            subtype_capture: value.tag,
        });
    }
    if *kind == ContributionKind::AddChosenSubtype
        && matches!(
            value.value_type,
            ValueType::Subtype | ValueType::BasicLandType
        )
    {
        return Some(crate::StaticOperation::AddCapturedSubtype {
            target_capture: recipient.tag,
            subtype_capture: value.tag,
        });
    }
    if *kind == ContributionKind::GrantChosenLandwalk
        && value.value_type == ValueType::BasicLandType
        && recipient.tag != value.tag
    {
        return Some(crate::StaticOperation::GrantCapturedLandTypeLandwalk {
            target_capture: recipient.tag,
            land_type_capture: value.tag,
        });
    }
    (*kind == ContributionKind::SetChosenBasicLandType
        && value.value_type == ValueType::BasicLandType)
        .then_some(crate::StaticOperation::SetCapturedBasicLandType {
            target_capture: recipient.tag,
            land_type_capture: value.tag,
            until_controller_untap: false,
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{contribution, resolution};
    use crate::{StaticOperation, decode_static_operation};
    use vizier_rules::{ContributionKind, ValueType};

    pub(crate) fn chosen_type_contribution_refuses_malformed_capture_contracts() {
        let program = contribution();
        assert_eq!(
            decode_static_operation(&program).unwrap(),
            StaticOperation::SetCapturedCreatureType {
                target_capture: 0,
                subtype_capture: 1
            }
        );
        for value_type in [ValueType::Int, ValueType::Color, ValueType::BasicLandType] {
            let mut mutant = program.clone();
            mutant.captures[1].value_type = value_type;
            assert!(decode_static_operation(&mutant).is_err());
        }
        let mut mutant = program;
        mutant.captures.swap(0, 1);
        assert!(decode_static_operation(&mutant).is_err());
        assert_eq!(ContributionKind::SetCreatureType.tag(), 45);
        assert_eq!(
            ContributionKind::from_tag(45),
            Some(ContributionKind::SetCreatureType)
        );
        assert_eq!(ContributionKind::from_tag(255), None);
        assert_eq!(resolution().captures, contribution().captures);
        assert_eq!(
            super::attached_resolution().captures,
            super::attached_contribution().captures
        );
        assert_eq!(
            super::attached_contribution().captures[0].kind,
            vizier_rules::CaptureKind::LockedTarget
        );
        assert_eq!(
            decode_static_operation(&super::attached_contribution()).unwrap(),
            StaticOperation::SetCapturedCreatureType {
                target_capture: 0,
                subtype_capture: 1
            }
        );
    }
}
