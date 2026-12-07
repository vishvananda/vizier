//! Support is a Magic keyword action expanding to existing typed targets and counters.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, CounterChangeAmount, CounterKind, EffectRecipient,
    EffectSpec, PermanentType, TargetSpec, TargetSpecPredicate,
};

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

fn targets(maximum: u16, exclude_source: bool) -> Vec<TargetSpec> {
    if maximum == 0 {
        Vec::new()
    } else {
        vec![target(maximum, exclude_source)]
    }
}

fn effects(maximum: u16) -> Vec<EffectSpec> {
    if maximum == 0 {
        Vec::new()
    } else {
        vec![effect()]
    }
}

pub(crate) fn effect() -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(CounterKind::PlusOnePlusOne),
        amount: CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::AnnouncedTargets,
    })
}

pub(crate) fn support_entry(maximum: u16) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
        None,
        Some(crate::AbilityZone::Battlefield),
        effect(),
    );
    let AbilityAst::TriggeredEffects {
        targets: groups,
        effects: body,
        ..
    } = &mut ast
    else {
        return None;
    };
    *groups = targets(maximum, true);
    *body = effects(maximum);
    Some((ast, "keyword.support.entry", "support"))
}

pub(crate) fn support_spell(maximum: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(targets(maximum, false), effects(maximum), None),
        "keyword.support.spell",
        "support",
    )
}

pub(crate) fn support_activation(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    maximum: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: targets(maximum, true),
            mode_choice: None,
            effects: effects(maximum),
            duration: None,
        },
        "keyword.support.activated",
        "support",
    )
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
