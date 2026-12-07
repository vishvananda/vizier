use crate::{EffectSpec, TriggerStep};

/// "Create" in a source ability always uses its locked controller, even on
/// another player's upkeep. The boundary's active-player observation is distinct.
pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    let [EffectSpec::CreateToken { count, token }] = spec.effects.as_slice() else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Triggered
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || !spec.targets.is_empty()
        || token.copy_target
        || token.entry_mode != crate::TokenEntryMode::Standard
    {
        return None;
    }
    let mut program = crate::compiler_token::lower(count);
    program.kind = vizier_rules::ProgramKind::TriggerResolution;
    let controller = *program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == vizier_rules::ValueType::Player)?;
    program.captures.push(vizier_rules::CaptureSpec {
        tag: 1,
        kind: vizier_rules::CaptureKind::ControllerAtCreation,
        value_type: vizier_rules::ValueType::Player,
    });
    program.operations.insert(
        0,
        vizier_rules::Operation::Capture {
            capture_tag: 1,
            value: controller,
        },
    );
    Some(program)
}
