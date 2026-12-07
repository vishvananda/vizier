use crate::{AbilityKind, AbilitySpec, EffectSpec, StaticObjectRelation, StaticPermanentEffect};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, Operation, Program,
    ProgramKind, Register, SelectorKind, ValueType,
};

fn parts(
    spec: &AbilitySpec,
) -> Option<(&crate::StaticPermanentSelector, &[StaticPermanentEffect])> {
    (spec.kind == AbilityKind::Activated && spec.duration.is_some()).then_some(())?;
    let [
        EffectSpec::StaticSelectedPermanentEffects { selector, effects },
        rest @ ..,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (rest.is_empty() || matches!(rest, [EffectSpec::GiveAbility { .. }])).then_some(())?;
    (!effects.is_empty()).then_some((selector, effects))
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let (selector, effects) = parts(spec)?;
    let mut programs = effects
        .iter()
        .map(|part| {
            let mut program =
                crate::compiler_static_selected::static_selected_permanent_effects_program(
                    std::slice::from_ref(part),
                );
            program.captures = captures(selector.object_relation == StaticObjectRelation::Source);
            program
        })
        .collect::<Vec<_>>();
    if let [
        _,
        EffectSpec::GiveAbility {
            granted_ability_ordinal,
            ..
        },
    ] = spec.effects.as_slice()
    {
        let mut program =
            crate::compiler_static::targeted_grant_ability_program(*granted_ability_ordinal, false);
        program.captures = captures(selector.object_relation == StaticObjectRelation::Source);
        programs.push(program);
    }
    Some(programs)
}

fn captures(source: bool) -> Vec<CaptureSpec> {
    vec![CaptureSpec {
        tag: 0,
        kind: if source {
            CaptureKind::SourceAtCreation
        } else {
            CaptureKind::LockedTarget
        },
        value_type: if source {
            ValueType::Object
        } else {
            ValueType::Target
        },
    }]
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (selector, _) = parts(spec)?;
    let is_source = selector.object_relation == StaticObjectRelation::Source;
    let subject = Register::new(
        0,
        if is_source {
            ValueType::Object
        } else {
            ValueType::Target
        },
    );
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(3, ValueType::Duration);
    let mut operations = Vec::new();
    if !is_source {
        operations.push(Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        });
    }
    // The top-level source capture also declares the source parameter binding;
    // it must never consume a historical card selected to pay this activation.
    operations.push(Operation::Capture {
        capture_tag: 0,
        value: subject,
    });
    let body = vec![
        Operation::ConstDuration {
            out: duration,
            value: crate::compiler_continuous_effect::duration_kind(spec.duration.clone()?),
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
    ];
    let mut capabilities = vec![Capability::CoreAction(ActionKind::CreateContinuousEffect)];
    if !is_source {
        capabilities.push(Capability::TargetValidation);
    }
    if let [subtype] = selector.subtypes.as_slice() {
        is_source.then_some(())?;
        let set = Register::new(4, ValueType::ObjectSet);
        let subtype_reg = Register::new(5, ValueType::Subtype);
        let matching = Register::new(6, ValueType::ObjectSet);
        let object = Register::new(7, ValueType::Object);
        operations.extend([
            Operation::AsObjectSet {
                out: set,
                input: subject,
            },
            Operation::ConstSubtype {
                out: subtype_reg,
                value: subtype.clone(),
            },
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![set, subtype_reg],
                maximum: 1,
            },
            Operation::ForEach {
                collection: matching,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: body,
            },
        ]);
        capabilities.push(Capability::CandidateSelection);
    } else {
        selector.subtypes.is_empty().then_some(())?;
        operations.extend(body);
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![subject, ability],
        captures: captures(is_source),
        required_capabilities: capabilities.into_iter().collect(),
        operations,
    })
}
