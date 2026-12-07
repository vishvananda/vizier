//! CR 701.66: one target animation and one delayed successor return.
use crate::ability_spec::{one, spell_effects, trigger_ast_with_targets};
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, SourceTapCondition, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn land_target() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Land],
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
    }
}

pub(crate) fn spell_with_effects(
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let targets = effects
        .iter()
        .filter(|effect| matches!(effect, EffectSpec::Earthbend { .. }))
        .map(|_| one(land_target()))
        .collect();
    (
        spell_effects(targets, effects, None),
        "spell.earthbend",
        "earthbend",
    )
}

pub(crate) fn zone_trigger() -> TriggerSpec {
    TriggerSpec {
        observation_condition: None,
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(crate) fn trigger_with_effects(
    trigger: TriggerSpec,
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let targets = effects
        .iter()
        .filter(|effect| matches!(effect, EffectSpec::Earthbend { .. }))
        .map(|_| one(land_target()))
        .collect();
    (
        trigger_ast_with_targets(trigger, targets, effects),
        "trigger.earthbend",
        "earthbend",
    )
}

pub(super) fn prepare(
    effects: &mut [EffectSpec],
    choice: Option<&mut crate::ModeChoiceSpec>,
    ordinal: u32,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let mut linked = false;
    let modal_effects = choice
        .into_iter()
        .flat_map(|choice| &mut choice.modes)
        .flat_map(|mode| &mut mode.effects);
    for effect in effects.iter_mut().chain(modal_effects) {
        if let EffectSpec::Earthbend {
            return_ability_ordinal,
            ..
        } = effect
        {
            *return_ability_ordinal = ordinal;
            linked = true;
        }
    }
    linked.then(|| {
        (
            ordinal,
            return_ability(),
            "internal.earthbend_return",
            "internal.earthbend_return",
        )
    })
}

pub(super) fn return_ability() -> AbilityAst {
    let mut trigger = zone_trigger();
    trigger.subject = TriggerSubject::Any;
    trigger.from_zone = Some(AbilityZone::Battlefield);
    trigger.zone_change_reason = crate::ZoneChangeReasonFilter::DiesOrExiled;
    trigger_ast_with_targets(trigger, Vec::new(), vec![EffectSpec::EarthbendReturn])
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.effects == [EffectSpec::EarthbendReturn] {
        return Some(return_program());
    }
    if !spec
        .effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::Earthbend { .. }))
    {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let count = u16::try_from(spec.targets.len()).ok()?;
    let mut parameters = (0..count)
        .map(|index| Register::new(index, ValueType::Target))
        .collect::<Vec<_>>();
    let player = Register::new(count, ValueType::Player);
    let ability = Register::new(count + 1, ValueType::Ability);
    parameters.extend([player, ability]);

    let mut operations = Vec::new();
    let mut target_index = 0;
    let mut capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Earthbend),
    ]);
    for (index, effect) in spec.effects.iter().enumerate() {
        let offset = u16::try_from(index)
            .ok()?
            .checked_mul(2)?
            .checked_add(count + 2)?;
        let amount_value = Register::new(offset, ValueType::Int);
        let ordinal_value = Register::new(offset + 1, ValueType::Int);
        match effect {
            EffectSpec::Earthbend {
                amount,
                return_ability_ordinal,
            } => {
                let target = Register::new(target_index, ValueType::Target);
                target_index += 1;
                operations.extend([
                    Operation::ValidateTarget {
                        target,
                        target_spec: u32::from(target_index),
                    },
                    Operation::ConstInt {
                        out: amount_value,
                        value: i64::from(*amount),
                    },
                    Operation::ConstInt {
                        out: ordinal_value,
                        value: i64::from(*return_ability_ordinal),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::Earthbend,
                        inputs: vec![target, amount_value, ability, ordinal_value],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ]);
            }
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::AbilityController,
            }) => {
                capabilities.insert(Capability::LifeChangeProposal);
                operations.extend([
                    Operation::ConstInt {
                        out: amount_value,
                        value: *amount,
                    },
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        inputs: vec![player, amount_value],
                    },
                ]);
            }
            _ => return None,
        }
    }
    if target_index != count {
        return None;
    }
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

fn return_program() -> Program {
    let object = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let region = Register::new(3, ValueType::Region);
    let tapped = Register::new(4, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ZoneMoveWithTapState),
        ]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ResolveRegion {
                out: region,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::ZoneMoveWithTapState,
                inputs: vec![target, region, player, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::Earthbend {
            amount,
            return_ability_ordinal,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_EARTHBEND,
            );
            hash.u32(u32::from(*amount));
            hash.u32(*return_ability_ordinal);
        }
        EffectSpec::EarthbendReturn => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_RETURN_EARTHBENT_LAND,
        ),
        _ => return false,
    }
    true
}

pub(crate) fn reminder_mechanic(source: &str, mechanic: &'static str) -> &'static str {
    if mechanic == "earthbend" && source.contains("(Target land you control becomes") {
        "earthbend.reminder"
    } else if mechanic == "earthbend" && source.contains("(To earthbend ") {
        "earthbend.sequence_reminder"
    } else {
        mechanic
    }
}

#[cfg(test)]
#[path = "compiler_earthbend_tests.rs"]
pub(crate) mod tests;
