//! Type vocabulary for effect-defined face-down profiles. No printed face
//! in a small pack need name the artifact type or a profile's subtype.

use crate::PermanentType;
use vizier_rules::{ActionKind, Capability, FaceDownCreature, Operation, Program};

pub(super) fn collect(
    program: &Program,
    types: &mut Vec<PermanentType>,
    subtypes: &mut Vec<String>,
) {
    if [ActionKind::TurnFaceDown, ActionKind::ManifestCards]
        .into_iter()
        .any(|kind| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
        })
    {
        block(&program.operations, types, subtypes);
    }
}

fn block(operations: &[Operation], types: &mut Vec<PermanentType>, subtypes: &mut Vec<String>) {
    for (index, operation) in operations.iter().enumerate() {
        let profile = match operation {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                block(then_operations, types, subtypes);
                block(else_operations, types, subtypes);
                continue;
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                block(operations, types, subtypes);
                continue;
            }
            Operation::ApplyAction {
                kind: ActionKind::TurnFaceDown,
                inputs,
                ..
            } => {
                types.push(PermanentType::Creature);
                inputs.get(1)
            }
            Operation::ApplyAction {
                kind: ActionKind::ManifestCards,
                inputs,
                ..
            } => inputs.get(2),
            _ => continue,
        };
        let Some(profile) = profile else {
            continue;
        };
        // Both emitters write the constant in the action's own block.
        let value = operations[..index].iter().rev().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && out == profile
            {
                Some(*value)
            } else {
                None
            }
        });
        match value.and_then(FaceDownCreature::from_tag) {
            Some(FaceDownCreature::Cyberman) => {
                types.push(PermanentType::Artifact);
                subtypes.push("Cyberman".to_owned());
            }
            Some(FaceDownCreature::FiveFiveArtifact) => types.push(PermanentType::Artifact),
            Some(FaceDownCreature::Plain) | None => {}
        }
    }
}
