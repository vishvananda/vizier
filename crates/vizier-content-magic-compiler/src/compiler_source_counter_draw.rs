//! Source-counter-scaled controller draws use the existing counter query and draw proposal.

use crate::{AbilityKind, AbilitySpec, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Draw {
            count: crate::NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(counter)),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind == AbilityKind::Triggered
        && spec.trigger.is_some()
        && spec.targets.is_empty()
        && spec.duration.is_none())
    .then_some(())?;
    Some(program(*counter))
}

fn program(counter: CounterKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let counter_kind = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DrawProposal]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, count],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use crate::{AbilitySpec, CounterKind};
    use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind};

    pub(crate) fn source_counter_draw_queries_its_source_and_proposes_that_many_cards() {
        let (ast, _, _) =
            crate::compiler_triggers::attached_counter_draw::death_draw(CounterKind::Page);
        let spec = AbilitySpec::from_ast(&ast);
        let program = lower(&spec).expect("trigger counter draw");
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )));
        assert_eq!(CounterKind::Page.runtime_tag(), 55);
    }
}
