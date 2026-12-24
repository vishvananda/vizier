//! Bind declared source parameters independently of chosen cost objects.
use vizier_rules::ActionKind;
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
