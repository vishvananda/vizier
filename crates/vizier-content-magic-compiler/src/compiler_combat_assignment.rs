use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::{AbilityAst, CardCastingRestriction, EffectSpec, SpellEffectSpec, TargetSpecPredicate};

pub(crate) fn swap_blocks(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    attacking: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let (predicate, syntax, mechanic) = if attacking {
        (
            TargetSpecPredicate::BlockedAttackingCreature,
            "activated.reassign_blocks_between_attackers",
            "combat.reassign_blocks_between_attackers",
        )
    } else {
        (
            TargetSpecPredicate::SameController(Box::new(
                TargetSpecPredicate::BlockingCreatureControlledBy(
                    crate::TargetSpecControllerRelation::OpponentOfSourceController,
                ),
            )),
            "activated.reassign_blocks_between_blockers",
            "combat.reassign_blocks_between_blockers",
        )
    };
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 2,
                maximum: 2,
                predicate,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            mode_choice: None,
            effects: vec![EffectSpec::ReassignCombatBlocks {
                exchange_attackers: true,
            }],
            duration: None,
        },
        syntax,
        mechanic,
    )
}

pub(super) fn control_blockers() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::ControlBlockers,
                recipient: crate::EffectRecipient::AbilityController,
                duration: crate::EffectDuration::UntilEndOfCombat,
            }],
            None,
        ),
        "combat.control_blockers",
        "combat.control_blockers",
    )
}

pub(crate) fn reassign_defending_blocker() -> (AbilityAst, &'static str, &'static str) {
    (
        combat_spell(
            EffectSpec::ReassignCombatBlocks {
                exchange_attackers: false,
            },
            CardCastingRestriction::DeclareBlockersStep,
        ),
        "combat.reassign_defending_blocker",
        "combat.reassign_defending_blocker",
    )
}

pub(crate) fn force_blocks() -> (AbilityAst, &'static str, &'static str) {
    (
        combat_spell(
            EffectSpec::ForceBlockAllAttackers,
            CardCastingRestriction::CombatBeforeBlockers,
        ),
        "combat.force_block_all_attackers",
        "combat.force_block_all_attackers",
    )
}

fn combat_spell(effect: EffectSpec, restriction: CardCastingRestriction) -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![crate::ability_spec::one(
            TargetSpecPredicate::DefendingPlayerCreature,
        )],
        target_count_cost_increase: None,
        mode_choice: None,
        effects: vec![effect],
        duration: None,
        casting_restriction: Some(restriction),
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    })
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    // "You" is the resolving spell's controller, which a Player parameter
    // binds. An active-player query would name the wrong player whenever the
    // spell resolves on another player's turn or under another controller.
    if let EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::ControlBlockers,
        recipient: crate::EffectRecipient::AbilityController,
        duration: crate::EffectDuration::UntilEndOfCombat,
    } = effect
    {
        let controller = Register::new(0, ValueType::Player);
        let target = Register::new(1, ValueType::Target);
        let duration = Register::new(2, ValueType::Duration);
        let rule = Register::new(3, ValueType::CapturedRule);
        let rule_effect = crate::compiler_rule_effect::lower(
            vizier_rules::CapturedRuleKind::ControlBlockers,
            target,
            duration,
            rule,
            vizier_rules::DurationKind::UntilEndOfCombat,
        )?;
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([rule_effect.capability]),
            operations: std::iter::once(Operation::AsTarget {
                out: target,
                input: controller,
            })
            .chain(rule_effect.operations)
            .chain(std::iter::once(Operation::Return))
            .collect(),
        });
    }
    match effect {
        EffectSpec::ReassignCombatBlocks { exchange_attackers } => {
            Some(reassign_combat_blocks_program(*exchange_attackers))
        }
        EffectSpec::ForceBlockAllAttackers => Some(force_block_all_attackers_program()),
        _ => None,
    }
}

fn force_block_all_attackers_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let kind = ActionKind::ForceTargetBlocksAllAttackers;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ],
    }
}

fn reassign_combat_blocks_program(exchange_attackers: bool) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let exchange = Register::new(2, ValueType::Bool);
    let kind = ActionKind::ReassignCombatBlocks;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: vizier_rules::SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: if exchange_attackers { 2 } else { 1 },
            },
            Operation::ConstBool {
                out: exchange,
                value: exchange_attackers,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![targets, exchange],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocker_assignment_effects_lower_to_typed_actions() {
        let target = Register::new(0, ValueType::Target);
        let force = lower_effect(&EffectSpec::ForceBlockAllAttackers).unwrap();
        assert_eq!(force.parameters, vec![target]);
        assert_eq!(
            force.operations,
            vec![
                Operation::ValidateTarget {
                    target,
                    target_spec: 1
                },
                Operation::ApplyAction {
                    kind: ActionKind::ForceTargetBlocksAllAttackers,
                    inputs: vec![target],
                    continuation_slot: None,
                    item_bound: 2,
                },
                Operation::Return,
            ]
        );
        assert_eq!(
            force.required_capabilities,
            BTreeSet::from([
                Capability::TargetValidation,
                Capability::CoreAction(ActionKind::ForceTargetBlocksAllAttackers),
            ])
        );
        for exchange_attackers in [false, true] {
            let program = lower_effect(&EffectSpec::ReassignCombatBlocks { exchange_attackers })
                .expect("typed combat reassignment program");
            let ability = Register::new(0, ValueType::Ability);
            let targets = Register::new(1, ValueType::TargetSet);
            let exchange = Register::new(2, ValueType::Bool);
            assert_eq!(program.parameters, vec![ability]);
            assert_eq!(
                program.operations,
                vec![
                    Operation::Select {
                        out: targets,
                        selector: vizier_rules::SelectorKind::LegalTargets,
                        inputs: vec![ability],
                        maximum: if exchange_attackers { 2 } else { 1 },
                    },
                    Operation::ConstBool {
                        out: exchange,
                        value: exchange_attackers
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::ReassignCombatBlocks,
                        inputs: vec![targets, exchange],
                        continuation_slot: Some(0),
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                    Operation::Return,
                ]
            );
            assert_eq!(
                program.required_capabilities,
                BTreeSet::from([
                    Capability::CandidateSelection,
                    Capability::PlayerDecision,
                    Capability::CoreAction(ActionKind::ReassignCombatBlocks),
                ])
            );
            assert!(
                !program
                    .operations
                    .iter()
                    .any(|operation| matches!(operation, Operation::NativeCall { .. }))
            );
        }
    }
}
