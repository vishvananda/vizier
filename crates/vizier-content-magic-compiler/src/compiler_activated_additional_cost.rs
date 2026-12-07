use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate,
};

#[path = "compiler_activated_additional_cost_characteristics.rs"]
pub(crate) mod characteristics;
#[cfg(test)]
#[path = "compiler_activated_additional_cost/self_keyword.rs"]
pub(crate) mod self_keyword;

pub(crate) fn sacrificed_creature_toughness_life(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ObjectValueChange {
                object: EffectRecipient::AdditionalCostObject,
                player: EffectRecipient::AbilityController,
                value: crate::ObjectNumericValue::Toughness,
                proposal: crate::ProposalKind::LifeChange,
                divisor: 1,
            }],
            duration: None,
        },
        "activated.additional_sacrifice_life_equal_object_value",
        "life.gain_additional_cost_object_toughness",
    )
}

pub(crate) fn sacrificed_power_damage_and_exile(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAnyNumber(
                    TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                        PermanentType::Creature,
                    ]),
                ),
            )],
            targets: vec![crate::ability_spec::one(TargetSpecPredicate::Any)],
            mode_choice: None,
            effects: vec![EffectSpec::SacrificedCreaturesPowerDamageAndExile {
                recipient: EffectRecipient::Target,
            }],
            duration: None,
        },
        "activated.variable_set_power_damage_and_exile",
        "damage.variable_set_total_power_and_exile",
    )
}

pub(crate) fn sacrifice_creature_counter_subtype_bonus(
    activation: crate::ActivationSpec,
    removed: crate::CounterKind,
    subtype: String,
    bonus: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![crate::AdditionalCostSpec::Sacrifice(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::ChangeSourceCounters {
                    counter: removed,
                    amount: crate::ResolutionNumberExpression::Constant(-1),
                    maximum: None,
                },
                EffectSpec::Conditional {
                    condition: EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype),
                    effect: Box::new(EffectSpec::ChangeSourceCounters {
                        counter: bonus,
                        amount: crate::ResolutionNumberExpression::Constant(1),
                        maximum: None,
                    }),
                    otherwise: None,
                },
            ],
            duration: None,
        },
        "activated.additional_sacrifice_remove_counter_and_subtype_bonus",
        "counter.remove_source_and_subtype_bonus",
    )
}

pub(crate) fn discarded_land_damage(
    activation: crate::ActivationSpec,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard,
            )],
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::PlayerOrPlaneswalker,
            )],
            mode_choice: None,
            effects: vec![EffectSpec::Conditional {
                condition: EffectCondition::AdditionalCostObjectHasPermanentType(
                    PermanentType::Land,
                ),
                effect: Box::new(EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::Target,
                })),
                otherwise: None,
            }],
            duration: None,
        },
        "activated.additional_discard_land_damage",
        "damage.conditional_additional_cost_land",
    )
}

pub(crate) fn lower_conditional_damage(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if let Some(program) = lower_sacrificed_creatures_power_damage_and_exile(spec) {
        return Some(program);
    }
    let [
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::AdditionalCostObjectHasPermanentType(permanent_type),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        kind: (),
        amount: crate::NumberExpr::Constant(amount),
        recipient: crate::EffectRecipient::Target,
    }) = effect.as_ref()
    else {
        return None;
    };
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != crate::TargetSpecPredicate::PlayerOrPlaneswalker
    {
        return None;
    }
    let object = vizier_rules::Register::new(0, vizier_rules::ValueType::Object);
    let target = vizier_rules::Register::new(1, vizier_rules::ValueType::Target);
    let objects = vizier_rules::Register::new(2, vizier_rules::ValueType::ObjectSet);
    let type_mask = vizier_rules::Register::new(3, vizier_rules::ValueType::Int);
    let matching = vizier_rules::Register::new(4, vizier_rules::ValueType::ObjectSet);
    let matching_count = vizier_rules::Register::new(5, vizier_rules::ValueType::Int);
    let zero = vizier_rules::Register::new(6, vizier_rules::ValueType::Int);
    let condition = vizier_rules::Register::new(7, vizier_rules::ValueType::Bool);
    let damage = vizier_rules::Register::new(8, vizier_rules::ValueType::Int);
    Some(vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![object, target],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::CandidateSelection,
            vizier_rules::Capability::TargetValidation,
            vizier_rules::Capability::DamageProposal,
        ]),
        operations: vec![
            vizier_rules::Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            vizier_rules::Operation::AsObjectSet {
                out: objects,
                input: object,
            },
            vizier_rules::Operation::ConstInt {
                out: type_mask,
                value: i64::from(permanent_type.runtime_bit()),
            },
            vizier_rules::Operation::Select {
                out: matching,
                selector: vizier_rules::SelectorKind::ObjectsInSetByCardType,
                inputs: vec![objects, type_mask],
                maximum: 1,
            },
            vizier_rules::Operation::Query {
                out: matching_count,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![matching],
            },
            vizier_rules::Operation::ConstInt {
                out: zero,
                value: 0,
            },
            vizier_rules::Operation::CompareInt {
                out: condition,
                left: matching_count,
                right: zero,
                comparison: vizier_rules::IntegerComparison::GreaterThan,
            },
            vizier_rules::Operation::If {
                condition,
                then_operations: vec![
                    vizier_rules::Operation::ConstInt {
                        out: damage,
                        value: *amount,
                    },
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Damage,
                        inputs: vec![target, damage],
                    },
                ],
                else_operations: Vec::new(),
            },
            vizier_rules::Operation::Return,
        ],
    })
}

fn lower_sacrificed_creatures_power_damage_and_exile(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate != TargetSpecPredicate::Any
        || spec.additional_costs.as_slice()
            != [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAnyNumber(
                    TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                        PermanentType::Creature,
                    ]),
                ),
            )]
        || !matches!(
            spec.effects.as_slice(),
            [EffectSpec::SacrificedCreaturesPowerDamageAndExile {
                recipient: EffectRecipient::Target,
            }]
        )
    {
        return None;
    }
    let target = vizier_rules::Register::new(0, vizier_rules::ValueType::Target);
    let objects = vizier_rules::Register::new(1, vizier_rules::ValueType::ObjectSet);
    let source = vizier_rules::Register::new(2, vizier_rules::ValueType::Object);
    Some(vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![target, objects, source],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: vizier_rules::ValueType::Object,
        }],
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::TargetValidation,
            vizier_rules::Capability::DamageProposal,
            vizier_rules::Capability::ZoneMoveProposal,
            vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::DealSacrificedPowerDamageAndExile,
            ),
        ]),
        operations: vec![
            vizier_rules::Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            vizier_rules::Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DealSacrificedPowerDamageAndExile,
                inputs: vec![target, objects, source],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            vizier_rules::Operation::Return,
        ],
    })
}

pub(crate) fn lower_sacrifice_creature_counter_subtype_bonus(
    spec: &crate::AbilitySpec,
) -> Option<vizier_rules::Program> {
    let [
        crate::EffectSpec::ChangeSourceCounters {
            counter: removed_counter,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        },
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let crate::EffectSpec::ChangeSourceCounters {
        counter: bonus_counter,
        amount: crate::ResolutionNumberExpression::Constant(1),
        maximum: None,
    } = effect.as_ref()
    else {
        return None;
    };
    if !crate::compiler_clause_parts::valid_subtype(subtype)
        || spec.additional_costs.as_slice()
            != [crate::AdditionalCostSpec::Sacrifice(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )]
    {
        return None;
    }
    let object = vizier_rules::Register::new(0, vizier_rules::ValueType::Object);
    let source = vizier_rules::Register::new(1, vizier_rules::ValueType::Object);
    let ability = vizier_rules::Register::new(2, vizier_rules::ValueType::Ability);
    let source_target = vizier_rules::Register::new(3, vizier_rules::ValueType::Target);
    let objects = vizier_rules::Register::new(4, vizier_rules::ValueType::ObjectSet);
    let subtype_register = vizier_rules::Register::new(5, vizier_rules::ValueType::Subtype);
    let matching = vizier_rules::Register::new(6, vizier_rules::ValueType::ObjectSet);
    let matching_count = vizier_rules::Register::new(7, vizier_rules::ValueType::Int);
    let zero = vizier_rules::Register::new(8, vizier_rules::ValueType::Int);
    let is_subtype = vizier_rules::Register::new(9, vizier_rules::ValueType::Bool);
    let removed_kind = vizier_rules::Register::new(10, vizier_rules::ValueType::Int);
    let removed_amount = vizier_rules::Register::new(11, vizier_rules::ValueType::Int);
    let bonus_kind = vizier_rules::Register::new(12, vizier_rules::ValueType::Int);
    let bonus_amount = vizier_rules::Register::new(13, vizier_rules::ValueType::Int);
    Some(vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![object, source, ability],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::CandidateSelection,
            vizier_rules::Capability::CounterChangeProposal,
        ]),
        operations: vec![
            vizier_rules::Operation::AsObjectSet {
                out: objects,
                input: object,
            },
            vizier_rules::Operation::ConstSubtype {
                out: subtype_register,
                value: subtype.clone(),
            },
            vizier_rules::Operation::Select {
                out: matching,
                selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![objects, subtype_register],
                maximum: 1,
            },
            vizier_rules::Operation::Query {
                out: matching_count,
                kind: vizier_rules::QueryKind::ObjectSetSize,
                inputs: vec![matching],
            },
            vizier_rules::Operation::ConstInt {
                out: zero,
                value: 0,
            },
            vizier_rules::Operation::CompareInt {
                out: is_subtype,
                left: matching_count,
                right: zero,
                comparison: vizier_rules::IntegerComparison::GreaterThan,
            },
            vizier_rules::Operation::AsTarget {
                out: source_target,
                input: source,
            },
            vizier_rules::Operation::ConstInt {
                out: removed_kind,
                value: removed_counter.runtime_tag(),
            },
            vizier_rules::Operation::ConstInt {
                out: removed_amount,
                value: -1,
            },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                inputs: vec![source_target, removed_kind, removed_amount],
            },
            vizier_rules::Operation::ConstInt {
                out: bonus_kind,
                value: bonus_counter.runtime_tag(),
            },
            vizier_rules::Operation::ConstInt {
                out: bonus_amount,
                value: 1,
            },
            vizier_rules::Operation::If {
                condition: is_subtype,
                then_operations: vec![vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange,
                    inputs: vec![source_target, bonus_kind, bonus_amount],
                }],
                else_operations: Vec::new(),
            },
            vizier_rules::Operation::Return,
        ],
    })
}
