//! Bind declared source parameters independently of chosen cost objects.
use vizier_rules::ActionKind;
/// Resolve only the compiler's typed source marker, without instruction-shape inference.
pub(super) fn explicit_source_parameter(
    program: &vizier_rules::Program,
) -> Option<vizier_rules::Register> {
    let marker = vizier_content_magic::token_copy_program::EXPLICIT_SOURCE;
    if !program.captures.contains(&marker) {
        return None;
    }
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::Capture { capture_tag, value }
                if *capture_tag == marker.tag
                    && value.value_type == marker.value_type
                    && program.parameters.contains(value) =>
            {
                Some(*value)
            }
            _ => None,
        })
}

/// Identify the explicit self-reference operand, separately from chosen objects.
pub(super) fn source_parameter(program: &vizier_rules::Program) -> Option<vizier_rules::Register> {
    fn source(operations: &[vizier_rules::Operation]) -> Option<vizier_rules::Register> {
        operations.iter().find_map(|operation| match operation {
            vizier_rules::Operation::Select {
                selector:
                    vizier_rules::SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
                inputs,
                ..
            } => inputs.get(1).copied(),
            vizier_rules::Operation::ApplyAction {
                kind:
                    ActionKind::MeldObjects
                    // Embalm and eternalize copy their source, also where
                    // the cost chose other objects (CR 702.128a, 702.129a).
                    | ActionKind::Embalm
                    | ActionKind::InstantiateCopy
                    | ActionKind::MoveAttachedObject
                    | ActionKind::RelocateAttachedObjectWithTapState,
                inputs,
                ..
            } => inputs.first().copied(),
            vizier_rules::Operation::ForEach { operations, .. } => source(operations),
            _ => None,
        })
    }
    if let Some(parameter) = explicit_source_parameter(program) {
        return Some(parameter);
    }
    if let Some(parameter) = program.operations.iter().find_map(|operation| {
        let vizier_rules::Operation::Capture { capture_tag, value } = operation else {
            return None;
        };
        // An explicit damage source can be an observed object rather than the
        // resolving ability source. Its capture must not rebind that operand.
        (*capture_tag != vizier_rules::DAMAGE_SOURCE_CAPTURE
            && value.value_type == vizier_rules::ValueType::Object
            && program.parameters.contains(value)
            && program.captures.iter().any(|capture| {
                capture.tag == *capture_tag
                    && capture.kind == vizier_rules::CaptureKind::SourceAtCreation
                    && capture.value_type == value.value_type
            }))
        .then_some(*value)
    }) {
        return Some(parameter);
    }
    let target = source(&program.operations)?;
    if matches!(
        target.value_type,
        vizier_rules::ValueType::Object | vizier_rules::ValueType::Target
    ) && program.parameters.contains(&target)
    {
        return Some(target);
    }
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            vizier_rules::Operation::AsTarget { out, input }
                if *out == target && program.parameters.contains(input) =>
            {
                Some(*input)
            }
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::source_parameter;
    use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

    #[test]
    fn explicitly_marked_source_does_not_consume_an_observed_object() {
        let observed = Register::new(0, ValueType::Object);
        let source = Register::new(1, ValueType::Object);
        let mark = vizier_content_magic::token_copy_program::EXPLICIT_SOURCE;
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![observed, source],
            captures: vec![mark],
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::Capture {
                    capture_tag: mark.tag,
                    value: source,
                },
                Operation::Return,
            ],
        };
        assert_eq!(source_parameter(&program), Some(source));
        // An unrelated source-at-creation capture can precede the explicit
        // marker; it must not steal the resolving ability's source.
        let other = vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        };
        program.captures.push(other);
        program.operations.insert(
            0,
            Operation::Capture {
                capture_tag: other.tag,
                value: observed,
            },
        );
        assert_eq!(source_parameter(&program), Some(source));
        program.operations.remove(0);
        program.captures.pop();
        program.parameters.swap(0, 1);
        assert_eq!(source_parameter(&program), Some(source));
        program.captures.clear();
        assert_eq!(source_parameter(&program), None);
        program.captures.push(mark);
        program.operations[0] = Operation::Capture {
            capture_tag: mark.tag,
            value: Register::new(9, ValueType::Object),
        };
        assert_eq!(source_parameter(&program), None);
    }
}
