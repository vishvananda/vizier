//! Upkeep life loss reuses the canonical step trigger and life-change proposal.
use crate::compiler_object_set::{RegisterAllocator, select_objects};
use crate::{
    AbilityKind, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec, TriggerEffect,
    TriggerPlayer,
};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::Not(condition),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let EffectCondition::ObjectSetNonEmpty(selector) = condition.as_ref() else {
        return None;
    };
    let EffectSpec::TriggerPlayerChange {
        effect:
            TriggerEffect::LoseLife {
                player: TriggerPlayer::AbilityController,
                amount,
            },
    } = effect.as_ref()
    else {
        return None;
    };
    let mut program =
        crate::compiler_effects::player_effect_trigger(-*amount, false, ProposalKind::LifeChange);
    let player = program.parameters[0];
    let mut registers = RegisterAllocator::after(Register::new(1, ValueType::Int));
    let (mut operations, objects) = select_objects(
        selector,
        None,
        Some((EffectRecipient::AbilityController, player)),
        &mut registers,
    )?;
    let count = registers.next(ValueType::Int);
    let zero = registers.next(ValueType::Int);
    let empty = registers.next(ValueType::Bool);
    operations.extend([
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![objects],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: empty,
            left: count,
            right: zero,
            comparison: IntegerComparison::Equal,
        },
        Operation::If {
            condition: empty,
            then_operations: program.operations,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    program.operations = operations;
    program
        .required_capabilities
        .extend([Capability::RegionQuery, Capability::CandidateSelection]);
    Some(program)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ReminderPolicy, RulesTextRenderer, TriggerControllerScope, TriggerStep};

    pub(crate) fn assert_upkeep_life_loss_contract() {
        amounts_and_conditions_compile_and_render();
        renderer_refuses_condition_and_amount_mutants();
    }

    fn amounts_and_conditions_compile_and_render() {
        let ruleset = crate::default_ruleset().unwrap();
        for (amount, tail) in [
            (1, ""),
            (2, ""),
            (12, ""),
            (2, " if you don't control an Ogre"),
            (3, " if you don't control a Goblin"),
        ] {
            let text = format!("At the beginning of your upkeep, you lose {amount} life{tail}.");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001b01", "name":"Generic Upkeep Subject", "layout":"normal", "type_line":"Creature — Demon", "power":"4", "toughness":"4", "oracle_text":text});
            let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert!(trigger.intervening_condition.is_none());
            assert!(trigger.observation_condition.is_none());
            let program = &card.abilities[0].program;
            assert_eq!(
                program.parameters,
                vec![Register::new(0, ValueType::Player)]
            );
            assert_eq!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::If { .. })),
                !tail.is_empty()
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let block = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(block.is_complete(), "{:?}", block.errors);
            let rendered = block.plain_text(&catalog).unwrap();
            assert_eq!(rendered, text);
        }
    }

    fn renderer_refuses_condition_and_amount_mutants() {
        let ruleset = crate::default_ruleset().unwrap();
        for conditional in [false, true] {
            let text = if conditional {
                "At the beginning of your upkeep, you lose 2 life if you don't control an Ogre."
            } else {
                "At the beginning of your upkeep, you lose 2 life."
            };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001b02", "name":"Generic Life Loss Mutant", "layout":"normal", "type_line":"Enchantment", "oracle_text":text});
            let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let program = catalog
                .programs
                .iter_mut()
                .find(|program| program.kind == vizier_rules::ProgramKind::TriggerResolution)
                .unwrap();
            if conditional {
                let operation = program
                    .operations
                    .iter_mut()
                    .find(|op| matches!(op, Operation::CompareInt { .. }))
                    .unwrap();
                let Operation::CompareInt { comparison, .. } = operation else {
                    unreachable!()
                };
                *comparison = IntegerComparison::GreaterThan;
            } else {
                let Operation::ConstInt { value, .. } = &mut program.operations[0] else {
                    unreachable!()
                };
                *value = 2;
            }
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(
                !rendered.is_complete(),
                "mutated condition or life gain must not render as life loss"
            );
        }
    }
}
