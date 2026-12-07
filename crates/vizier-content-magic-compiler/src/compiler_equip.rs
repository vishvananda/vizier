use crate::ability_spec::{activated_effects, ordinary_activation};
use crate::{
    AbilityAst, EffectSpec, ManaCostExpr, ManaSymbol, PermanentType, TargetChooser, TargetSpec,
    TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn lower_attachment(spec: &crate::AbilitySpec) -> Option<Program> {
    match spec.effects.as_slice() {
        [EffectSpec::AttachSourceToTarget { optional: false }] => Some(lower_effect()),
        [EffectSpec::Primitive(crate::EffectPrimitive::DetachSource)] => {
            Some(crate::compiler_reconfigure::lower_detach())
        }
        _ => None,
    }
}

pub(super) fn lower_effect() -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::AttachSourceToTarget),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachSourceToTarget,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// The target of Equip must be a creature controlled by the ability's source controller.
#[must_use]
pub fn equip_target_spec() -> TargetSpec {
    TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate: TargetSpecPredicate::PermanentCharacteristics {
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
            controller: TargetSpecControllerRelation::SourceController,
            owner: TargetSpecOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
        distinct: true,
        chooser: TargetChooser::AbilityController,
    }
}

pub(crate) fn equip_generic(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    let mut activation = ordinary_activation(
        ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(amount)],
        },
        false,
    );
    activation.timing = crate::ActivationTiming::Sorcery;
    (
        activated_effects(
            activation,
            vec![equip_target_spec()],
            vec![EffectSpec::AttachSourceToTarget { optional: false }],
            None,
        ),
        "keyword.equip",
        "attachment.equip_target_creature",
    )
}

/// Source attachment is also used by Auras; only the Equip contract receives
/// Equipment restrictions and cost modifiers.
pub(super) fn is_equip_spec(spec: &crate::AbilitySpec) -> bool {
    spec.kind == crate::AbilityKind::Activated
        && spec.effects.as_slice() == [EffectSpec::AttachSourceToTarget { optional: false }]
        && spec.targets.as_slice() == [equip_target_spec()]
        && spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.timing == crate::ActivationTiming::Sorcery)
}
