use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, ProposalKind, Register, ValueType,
};

use crate::ability_spec::{EffectSpec, SpellEffectSpec, TriggerSpec};
use crate::compiler_continuous_effect::duration_kind;
use crate::semantic_tag::combat::EFFECT_DEAL_POWER_DAMAGE_TO_TARGET_AND_PREVENT_COMBAT_DAMAGE;
use crate::semantic_tag::procedures::{
    EFFECT_PARTITION_DEFENDERS_AND_RESTRICT_BLOCKS,
    EFFECT_REPLACE_BLOCK_DECLARATION_WITH_RANDOM_PILES,
};
use crate::{
    AbilityAst, CounterKind, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};

#[path = "compiler_unblocked_damage.rs"]
mod unblocked_optional_damage;
pub(super) use unblocked_optional_damage::lower_effect as lower_unblocked_optional_damage;
pub(crate) use unblocked_optional_damage::{
    attached as attached_unblocked_damage, damage_amount as unblocked_damage_amount,
    source as source_unblocked_damage,
};
pub(crate) fn targeted_unblocked_counter(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                    crate::PermanentType::Creature,
                ]),
            )],
            delayed_source_counter_effects(CounterKind::Cube),
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "activated.delayed_targeted_unblocked_counter",
        "combat.delayed_targeted_unblocked_counter",
    )
}

pub(super) fn delayed_source_counter_effects(counter: CounterKind) -> Vec<EffectSpec> {
    vec![
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
            recipient: crate::EffectRecipient::Target,
            duration: crate::EffectDuration::UntilEndOfTurn,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: crate::CounterChangeAmount::Fixed(1),
            recipient: crate::EffectRecipient::Source,
        }),
    ]
}

pub(super) fn delayed_source_counter(effects: &[EffectSpec]) -> Option<CounterKind> {
    let [
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
            recipient: crate::EffectRecipient::Target,
            duration: crate::EffectDuration::UntilEndOfTurn,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: crate::CounterChangeAmount::Fixed(1),
            recipient: crate::EffectRecipient::Source,
        }),
    ] = effects
    else {
        return None;
    };
    Some(*counter)
}

pub(super) fn labeled_defender_partition() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::PartitionDefendersAndRestrictBlocks],
            duration: None,
        },
        "trigger.ordered_effects",
        "combat.left_right_partition",
    )
}

pub(super) fn random_block_assignment() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::ReplaceBlockDeclarationWithRandomPiles],
            None,
        ),
        "spell.ordered_effects",
        "combat.random_pile_assignment",
    )
}

pub(crate) fn delayed_unblocked_power_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: Vec::new(),
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage],
            duration: Some(crate::EffectDuration::UntilEndOfTurn),
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.delayed_attacker_unblocked_power_damage",
        "combat.delayed_attacker_unblocked_power_damage",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if matches!(effect, EffectSpec::PartitionDefendersAndRestrictBlocks) {
        let attacker_controller = Register::new(0, ValueType::Player);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![attacker_controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::PartitionDefendersAndRestrictBlocks),
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::PartitionDefendersAndRestrictBlocks,
                    inputs: vec![attacker_controller],
                    continuation_slot: Some(0),
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        });
    }
    if matches!(effect, EffectSpec::ReplaceBlockDeclarationWithRandomPiles) {
        let controller = Register::new(0, ValueType::Player);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(
                ActionKind::CreateRandomPileBlockDeclarationReplacement,
            )]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::CreateRandomPileBlockDeclarationReplacement,
                    inputs: vec![controller],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        });
    }
    matches!(
        effect,
        EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage
    )
    .then(deal_power_damage_program)
}

pub(super) fn targeted_unblocked_program() -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let target = Register::new(1, ValueType::Target);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, target],
        captures: vec![vizier_rules::CaptureSpec {
            tag: crate::compiler_schedule::DELAYED_TARGET_CAPTURE,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: crate::compiler_schedule::DELAYED_TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: duration_kind(crate::EffectDuration::UntilEndOfTurn),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn targeted_unblocked_counter_program(counter: CounterKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let attacker = Register::new(1, ValueType::Object);
    let source_target = Register::new(2, ValueType::Target);
    let attacker_target = Register::new(3, ValueType::Target);
    let counter_kind = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    let assignment = crate::compiler_rule_effect::lower(
        vizier_rules::CapturedRuleKind::AssignsNoCombatDamage,
        attacker_target,
        Register::new(6, ValueType::Duration),
        Register::new(7, ValueType::CapturedRule),
        vizier_rules::DurationKind::UntilEndOfTurn,
    )
    .expect("typed no-assignment rule");
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, attacker],
        captures: vec![vizier_rules::CaptureSpec {
            tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CounterChangeProposal,
            assignment.capability,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
                value: source,
            },
            Operation::AsTarget {
                out: attacker_target,
                input: attacker,
            },
        ]
        .into_iter()
        .chain(assignment.operations)
        .chain([
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source_target, counter_kind, amount],
            },
            Operation::Return,
        ])
        .collect(),
    }
}

pub(super) fn deal_power_damage_program() -> Program {
    vizier_content_magic::attached_combat_power_damage_program()
}

pub(super) fn delayed_unblocked_program(effect_duration: &crate::EffectDuration) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let controller = Register::new(1, ValueType::Player);
    let subject = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: subject,
                input: controller,
            },
            Operation::ConstDuration {
                out: duration,
                value: duration_kind(effect_duration.clone()),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, subject, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let tag = match effect {
        EffectSpec::PartitionDefendersAndRestrictBlocks => {
            EFFECT_PARTITION_DEFENDERS_AND_RESTRICT_BLOCKS
        }
        EffectSpec::ReplaceBlockDeclarationWithRandomPiles => {
            EFFECT_REPLACE_BLOCK_DECLARATION_WITH_RANDOM_PILES
        }
        EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage => {
            hash.tag(EFFECT_DEAL_POWER_DAMAGE_TO_TARGET_AND_PREVENT_COMBAT_DAMAGE);
            return true;
        }
        _ => return false,
    };
    hash.tag(tag);
    true
}

/// A captured attached combatant deals its power damage only if the ability
/// controller accepts on resolution. Its required target is announced first.
pub(crate) fn is_attached_blocked_power_damage(spec: &crate::AbilitySpec) -> bool {
    spec.kind == crate::AbilityKind::Triggered
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::BecomesBlocked
                && trigger.subject == TriggerSubject::AttachedObject
        })
        && spec.effects == [EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage]
}

pub(crate) fn lower_attached_blocked_power_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    is_attached_blocked_power_damage(spec)
        .then(vizier_content_magic::attached_combat_power_damage_program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combat_partition_cards_compile_from_oracle_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for source in [
            r#"{"oracle_id":"a2310312-6e1e-4e34-a351-9aef499a810f","name":"Raging River","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"Whenever one or more creatures you control attack, each defending player divides all creatures without flying they control into a \"left\" pile and a \"right\" pile. Then, for each attacking creature you control, choose \"left\" or \"right.\" That creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label."}"#,
            r#"{"oracle_id":"9cf44db4-627a-4197-9588-6da72e41f03d","name":"Camouflage","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Cast this spell only during your declare attackers step.\nThis turn, instead of declaring blockers, each defending player chooses any number of creatures they control and divides them into a number of piles equal to the number of attacking creatures for whom that player is the defending player. Creatures those players control that can block additional creatures may likewise be put into additional piles. Assign each pile to a different one of those attacking creatures at random. Each creature in a pile that can block the creature that pile is assigned to does so. (Piles can be empty.)"}"#,
        ] {
            let card = crate::compile_oracle_fixture(source, &ruleset)
                .expect("combat-partition card compiles");
            if card.card.name == "Raging River" {
                assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
                assert!(
                    card.abilities[0]
                        .program
                        .operations
                        .iter()
                        .any(|operation| {
                            matches!(
                                operation,
                                Operation::ApplyAction {
                                    kind: ActionKind::PartitionDefendersAndRestrictBlocks,
                                    ..
                                }
                            )
                        })
                );
            } else {
                assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
                assert!(
                    card.abilities[0]
                        .program
                        .operations
                        .iter()
                        .any(|operation| {
                            matches!(
                                operation,
                                Operation::ApplyAction {
                                    kind: ActionKind::CreateRandomPileBlockDeclarationReplacement,
                                    ..
                                }
                            )
                        })
                );
            }
        }
    }
}
