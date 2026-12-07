//! Attached predefined tokens compose ordinary trigger and activation envelopes.
use crate::{AbilityKind, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let (draw, effect) = match spec.effects.as_slice() {
        [effect] => (false, effect),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            }),
            effect,
        ] => (true, effect),
        _ => return None,
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
        recipient: EffectRecipient::Target,
        ..
    }) = effect
    else {
        return None;
    };
    let [group] = spec.targets.as_slice() else {
        return None;
    };
    (draw || group.minimum == 0).then_some(())?;
    (group.maximum == 1).then_some(())?;
    let ability = Register::new(0, ValueType::Ability);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let targets = Register::new(3, ValueType::TargetSet);
    let target = Register::new(4, ValueType::Target);
    let count = Register::new(5, ValueType::Int);
    let mut capabilities = [
        Capability::CandidateSelection,
        Capability::CreateTokenProposal,
        Capability::CoreAction(ActionKind::TokenCreationAttached),
    ]
    .into_iter()
    .collect::<std::collections::BTreeSet<_>>();
    let mut operations = Vec::new();
    if draw {
        capabilities.insert(Capability::DrawProposal);
        operations.extend([
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, count],
            },
        ]);
    }
    operations.extend([
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum: 1,
        },
        Operation::ForEach {
            collection: targets,
            item: target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ApplyAction {
                kind: ActionKind::TokenCreationAttached,
                inputs: vec![target, definition, controller],
                continuation_slot: None,
                item_bound: 1,
            }],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![ability, definition, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}
