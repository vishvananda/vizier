//! Ordered draws and token creation share one lowering for every token definition.
use crate::{EffectRecipient, EffectSpec, NumberExpr, ResolutionNumberExpression};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(crate) fn lower_draw_then_token(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(draw_count),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(token_count),
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind != crate::AbilityKind::Static).then_some(())?;
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let draw = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![definition, controller],
        captures: Vec::new(),
        required_capabilities: [Capability::DrawProposal, Capability::CreateTokenProposal]
            .into_iter()
            .collect(),
        operations: vec![
            Operation::ConstInt {
                out: draw,
                value: *draw_count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, draw],
            },
            Operation::ConstInt {
                out: count,
                value: *token_count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, count],
            },
            Operation::Return,
        ],
    })
}
