//! Reflexive follow-up definitions belong to the creating spell, not its token.
use crate::compiler_collect_evidence::ReflexiveSpec;
use crate::{AbilityAst, AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

pub(crate) fn attach_fight(
    mut spell: crate::SpellEffectSpec,
    target: crate::TargetSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let (mut followup, ..) = crate::compiler_fight::entry(target.predicate.clone(), false);
    let AbilityAst::TriggeredEffects {
        targets, trigger, ..
    } = &mut followup
    else {
        return None;
    };
    targets[0] = target;
    trigger.subject = crate::TriggerSubject::Any;
    trigger.from_zone = None;
    trigger.to_zone = Some(crate::AbilityZone::Battlefield);
    trigger.object_filter = None;
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
            recipient: EffectRecipient::Target,
            trigger,
            ..
        }),
    ] = spell.effects.as_mut_slice()
    else {
        return None;
    };
    *trigger = Some(Box::new(ReflexiveSpec {
        ordinal: 0,
        ability: Box::new(followup),
        syntax: "internal.attached_creation_fight",
        mechanic: "fight.source_entry",
    }));
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.attached_creation_reflexive",
        "object.create_attached_token",
    ))
}

pub(crate) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(spell) = ast else {
        return None;
    };
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
            trigger: Some(trigger),
            ..
        }),
    ] = spell.effects.as_mut_slice()
    else {
        return None;
    };
    trigger.ordinal = u32::MAX.checked_sub(u32::try_from(index).ok()?)?;
    Some((
        trigger.ordinal,
        *trigger.ability.clone(),
        trigger.syntax,
        trigger.mechanic,
    ))
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
            trigger: Some(trigger),
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let ordinal = trigger.ordinal;
    let mut primary = spec.clone();
    let [EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached { trigger, .. })] =
        primary.effects.as_mut_slice()
    else {
        return None;
    };
    *trigger = None;
    let mut program = crate::compiler_role_token::lower(&primary)?;
    let register = Register::new(3, ValueType::Int);
    program.operations.insert(
        0,
        Operation::ConstInt {
            out: register,
            value: i64::from(ordinal),
        },
    );
    for operation in &mut program.operations {
        if let Operation::ApplyAction { kind, inputs, .. } = operation
            && *kind == ActionKind::TokenCreationAttached
        {
            *kind = ActionKind::ReflexiveAttachedCreation;
            inputs.push(register);
        }
    }
    program
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::TokenCreationAttached));
    program.required_capabilities.insert(Capability::CoreAction(
        ActionKind::ReflexiveAttachedCreation,
    ));
    Some(program)
}

pub(crate) fn hash_trigger(
    hash: &mut vizier_core::CanonicalHasher,
    trigger: Option<&ReflexiveSpec>,
) {
    if let Some(trigger) = trigger {
        hash.bytes(b"attached-creation-reflexive-v1");
        hash.u32(trigger.ordinal);
        crate::hash::hash_ability_ast(hash, &trigger.ability);
    }
}
