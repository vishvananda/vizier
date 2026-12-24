//! Optional entry returns share the canonical target-movement continuation.
use crate::EffectSpec;

pub(super) fn lower_discard_draw(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{
        ActionKind, Capability, CaptureKind, CaptureSpec, DecisionKind, Operation, Program,
        ProgramKind, Register, SelectorKind, ValueType,
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::DiscardOneThenDraw {
        discard: vizier_content_text::effect::DiscardSelection::EntireHand,
        count: crate::NumberExpr::Constant(count),
        recipient: crate::EffectRecipient::AbilityController,
        optional,
    }) = effect
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count) {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let options = Register::new(1, ValueType::DecisionOptionSet);
    let answer = Register::new(2, ValueType::Bool);
    let number = Register::new(3, ValueType::Int);
    let body = vec![
        Operation::ApplyAction {
            kind: ActionKind::DiscardHand,
            inputs: vec![player],
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: number,
            value: *count,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs: vec![player, number],
        },
    ];
    let mut operations = vec![Operation::Capture {
        capture_tag: 0,
        value: player,
    }];
    let mut required_capabilities = std::collections::BTreeSet::from([
        Capability::CoreAction(ActionKind::DiscardHand),
        Capability::DrawProposal,
    ]);
    if *optional {
        required_capabilities.extend([Capability::CandidateSelection, Capability::PlayerDecision]);
        operations.extend([
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: answer,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: answer,
                then_operations: body,
                else_operations: Vec::new(),
            },
        ]);
    } else {
        operations.extend(body);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities,
        operations,
    })
}

pub(crate) mod spell_return {
    //! Cast-triggered optional reanimation with a subtype union in the controller's graveyard.
}

pub(crate) mod pump_set {
    //! Entry effects apply the existing locked creature-set pump and keyword action.
    use crate::{AbilityKind, AbilitySpec, EffectSpec};

    pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
        if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
            return None;
        }
        let [
            effect @ EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                ..
            }),
        ] = spec.effects.as_slice()
        else {
            return None;
        };
        Some(
            crate::compiler_continuous_effect::object_set_pump_resolution(
                effect,
                spec.duration.clone()?,
                vizier_rules::ProgramKind::TriggerResolution,
            ),
        )
    }
}

pub(crate) mod attack_tokens {}

pub(crate) mod attack_payment {
    //! Source attack with a fixed payment alternative to controller damage.
}
