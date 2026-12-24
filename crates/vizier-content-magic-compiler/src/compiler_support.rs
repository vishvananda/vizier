//! Support is a Magic keyword action expanding to existing typed targets and counters.
use crate::{AbilityKind, AbilitySpec};
#[cfg(test)]
use crate::{PermanentType, TargetSpec, TargetSpecPredicate};

#[cfg(test)]
pub(crate) fn target(maximum: u16, exclude_source: bool) -> TargetSpec {
    let predicate = if exclude_source {
        TargetSpecPredicate::PermanentCharacteristics {
            required_types: vec![PermanentType::Creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: crate::TargetSpecControllerRelation::Any,
            owner: crate::TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: true,
            comparisons: Vec::new(),
        }
    } else {
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    };
    TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 0,
        maximum,
        predicate,
        distinct: true,
        chooser: crate::TargetChooser::AbilityController,
    }
}

#[cfg(test)]
fn targets(maximum: u16, exclude_source: bool) -> Vec<TargetSpec> {
    if maximum == 0 {
        Vec::new()
    } else {
        vec![target(maximum, exclude_source)]
    }
}

pub(crate) fn lower_empty(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{Operation, Program, ProgramKind};
    if spec.kind == AbilityKind::Static
        || !spec.targets.is_empty()
        || !spec.effects.is_empty()
        || spec.duration.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || spec.mode_choice.is_some()
    {
        return None;
    }
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![Operation::Return],
    })
}

#[cfg(test)]
#[path = "compiler_support_tests.rs"]
pub(crate) mod tests;
