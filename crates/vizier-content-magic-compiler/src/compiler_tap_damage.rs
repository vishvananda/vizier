//! Resolution for a target-set tap followed by a keyword-filtered damage pass.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate,
};

pub(crate) fn tap_creatures_then_damage_flying() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::chosen_x(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            vec![
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::Conditional {
                    condition: EffectCondition::TargetHasKeyword(crate::GrantedKeyword::Flying),
                    effect: Box::new(EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(2),
                        recipient: EffectRecipient::Target,
                    })),
                    otherwise: None,
                },
            ],
            None,
        ),
        "spell.tap_targets_and_damage_flying",
        "tap.target_creatures_damage_flying",
    )
}

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Spell
        || target.minimum != 0
        || target.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate != TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    {
        return None;
    }
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Conditional {
            condition: EffectCondition::TargetHasKeyword(crate::GrantedKeyword::Flying),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(
        effect.as_ref(),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(2),
            recipient: EffectRecipient::Target,
        })
    ) {
        return None;
    }

    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let target = Register::new(2, ValueType::Target);
    let tapped = Register::new(3, ValueType::Bool);
    let flying = Register::new(4, ValueType::Int);
    let has_flying = Register::new(5, ValueType::Bool);
    let amount = Register::new(6, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::DamageProposal,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ConstInt {
                out: flying,
                value: crate::GrantedKeyword::Flying.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 2,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![target, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: has_flying,
                        kind: QueryKind::TargetHasKeyword,
                        inputs: vec![target, flying],
                    },
                    Operation::If {
                        condition: has_flying,
                        then_operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::Damage,
                            inputs: vec![target, amount],
                        }],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    })
}
