//! Player-counter clauses share a counter proposal regardless of the spell's
//! other ordered effects.

use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, CounterKind, EffectRecipient, EffectSpec, NumberExpr,
    PlayerCounterRecipients, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    SelectorKind, ValueType,
};

fn change(amount: i64, recipients: PlayerCounterRecipients) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
        counter: CounterKind::Poison,
        amount,
        recipients,
    })
}

pub(crate) fn destroy_then_poison(
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(predicate)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                },
                change(amount, PlayerCounterRecipients::TargetController),
            ],
            None,
        ),
        "spell.destroy_target_then_counter_controller",
        "counter.player_change",
    )
}

pub(crate) fn draw_lose_life_poison(
    draw: i64,
    life: i64,
    amount: i64,
    targeted: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let (targets, recipient, poisoned, syntax) = if targeted {
        (
            vec![one(TargetSpecPredicate::Player)],
            EffectRecipient::Target,
            PlayerCounterRecipients::Target,
            "spell.target_draw_life_counters",
        )
    } else {
        (
            Vec::new(),
            EffectRecipient::AbilityController,
            PlayerCounterRecipients::EachOpponent,
            "spell.controller_draw_life_opponent_counters",
        )
    };
    (
        spell_effects(
            targets,
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(draw),
                    recipient,
                }),
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(-life),
                    recipient,
                }),
                change(amount, poisoned),
            ],
            None,
        ),
        syntax,
        "counter.player_change",
    )
}

pub(crate) fn poison_spell(
    amount: i64,
    recipients: PlayerCounterRecipients,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            if recipients == PlayerCounterRecipients::Target {
                vec![one(TargetSpecPredicate::Player)]
            } else {
                Vec::new()
            },
            vec![change(amount, recipients)],
            None,
        ),
        "spell.player_counter_change",
        "counter.player_change",
    )
}

fn player_counter(effect: &EffectSpec) -> Option<(CounterKind, i64, PlayerCounterRecipients)> {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
            counter,
            amount,
            recipients,
        }) if *amount > 0 => Some((*counter, *amount, *recipients)),
        _ => None,
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let Some((counter, amount, recipients)) = player_counter(effect) else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::players::EFFECT_PLAYER_COUNTER_CHANGE,
    );
    hash.i64(counter.runtime_tag());
    hash.i64(amount);
    hash.tag(match recipients {
        PlayerCounterRecipients::AbilityController => 4,
        PlayerCounterRecipients::Target => 1,
        PlayerCounterRecipients::TargetController => 2,
        PlayerCounterRecipients::EachOpponent => 3,
    });
    true
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let (counter, amount, recipients) = player_counter(spec.effects.last()?)?;
    let (targeted, destroy, draw, life) = match spec.effects.as_slice() {
        [EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters { .. })] => (
            recipients == PlayerCounterRecipients::Target,
            false,
            None,
            None,
        ),
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: true,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters { .. }),
        ] if recipients == PlayerCounterRecipients::TargetController => (true, true, None, None),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(draw),
                recipient: draw_recipient,
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(life),
                recipient: life_recipient,
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters { .. }),
        ] if *draw > 0
            && *life < 0
            && draw_recipient == life_recipient
            && ((*draw_recipient == EffectRecipient::Target
                && recipients == PlayerCounterRecipients::Target)
                || (*draw_recipient == EffectRecipient::AbilityController
                    && recipients == PlayerCounterRecipients::EachOpponent)) =>
        {
            (
                *draw_recipient == EffectRecipient::Target,
                false,
                Some(*draw),
                Some(*life),
            )
        }
        _ => return None,
    };
    let subject = Register::new(
        0,
        if destroy {
            ValueType::Target
        } else {
            ValueType::Player
        },
    );
    let controller = Register::new(1, ValueType::Player);
    let target_controller = Register::new(2, ValueType::Player);
    let draw_value = Register::new(3, ValueType::Int);
    let life_value = Register::new(12, ValueType::Int);
    let counter_kind = Register::new(4, ValueType::Int);
    let counter_amount = Register::new(5, ValueType::Int);
    let counter_target = Register::new(6, ValueType::Target);
    let players = Register::new(7, ValueType::PlayerSet);
    let player = Register::new(8, ValueType::Player);
    let is_opponent = Register::new(9, ValueType::Bool);
    let iteration_target = Register::new(10, ValueType::Target);
    let mut capabilities = BTreeSet::from([Capability::CounterChangeProposal]);
    let mut operations = Vec::new();
    if targeted {
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        });
    }
    if destroy {
        capabilities.insert(Capability::StateQuery);
        capabilities.insert(Capability::CoreAction(ActionKind::DestroyObject));
        operations.push(Operation::Query {
            out: target_controller,
            kind: QueryKind::TargetController,
            inputs: vec![subject],
        });
        operations.push(Operation::ConstBool {
            out: Register::new(11, ValueType::Bool),
            value: true,
        });
        operations.push(Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: vec![subject, Register::new(11, ValueType::Bool)],
            continuation_slot: None,
            item_bound: 1,
        });
    }
    if let Some(draw) = draw {
        capabilities.insert(Capability::DrawProposal);
        operations.push(Operation::ConstInt {
            out: draw_value,
            value: draw,
        });
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![if targeted { subject } else { controller }, draw_value],
        });
    }
    if let Some(life) = life {
        capabilities.insert(Capability::LifeChangeProposal);
        operations.push(Operation::ConstInt {
            out: life_value,
            value: life,
        });
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![if targeted { subject } else { controller }, life_value],
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: counter_kind,
            value: counter.runtime_tag(),
        },
        Operation::ConstInt {
            out: counter_amount,
            value: amount,
        },
    ]);
    match recipients {
        PlayerCounterRecipients::AbilityController | PlayerCounterRecipients::Target => {
            operations.push(Operation::AsTarget {
                out: counter_target,
                input: if recipients == PlayerCounterRecipients::AbilityController {
                    controller
                } else {
                    subject
                },
            });
            operations.push(Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![counter_target, counter_kind, counter_amount],
            });
        }
        PlayerCounterRecipients::TargetController => {
            operations.push(Operation::AsTarget {
                out: counter_target,
                input: target_controller,
            });
            operations.push(Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![counter_target, counter_kind, counter_amount],
            });
        }
        PlayerCounterRecipients::EachOpponent => {
            capabilities.extend([Capability::CandidateSelection, Capability::StateQuery]);
            operations.push(Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            operations.push(Operation::ForEach {
                collection: players,
                item: player,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: is_opponent,
                        kind: QueryKind::PlayersAreOpponents,
                        inputs: vec![controller, player],
                    },
                    Operation::If {
                        condition: is_opponent,
                        then_operations: vec![
                            Operation::AsTarget {
                                out: iteration_target,
                                input: player,
                            },
                            Operation::ProposeEvent {
                                kind: ProposalKind::CounterChange,
                                inputs: vec![iteration_target, counter_kind, counter_amount],
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
            });
        }
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: if targeted {
            vec![subject]
        } else {
            vec![controller]
        },
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn count_proposals(operations: &[Operation], count: &mut usize) {
        for operation in operations {
            match operation {
                Operation::ProposeEvent { .. } => *count += 1,
                Operation::ForEach { operations, .. } => count_proposals(operations, count),
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    count_proposals(then_operations, count);
                    count_proposals(else_operations, count);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn poison_spell_clauses_compile_as_ordered_typed_proposals() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (ordinal, text, expected_proposals) in [
            (1, "Target player gets three poison counters.", 1),
            (2, "Each opponent gets a poison counter.", 1),
            (
                3,
                "Destroy target creature with flying. Its controller gets a poison counter.",
                1,
            ),
            (
                4,
                "You draw two cards and you lose 2 life. Each opponent gets a poison counter.",
                3,
            ),
            (
                5,
                "Target player draws three cards, loses 3 life, and gets three poison counters.",
                3,
            ),
        ] {
            let source = format!(
                "{{\"oracle_id\":\"00000000-0000-4000-8000-{ordinal:012}\",\"name\":\"Generic Poison Spell\",\"layout\":\"normal\",\"mana_cost\":\"{{2}}{{B}}\",\"type_line\":\"Sorcery\",\"oracle_text\":\"{text}\"}}"
            );
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
            let program = &compiled.abilities[0].program;
            let mut proposals = 0;
            count_proposals(&program.operations, &mut proposals);
            assert_eq!(proposals, expected_proposals, "{text}");
            assert!(
                program
                    .required_capabilities
                    .contains(&Capability::CounterChangeProposal)
            );
        }
        for amount in [-1, 0] {
            let ast = spell_effects(
                vec![one(TargetSpecPredicate::Player)],
                vec![change(amount, PlayerCounterRecipients::Target)],
                None,
            );
            let spec = AbilitySpec::from_ast(&ast);
            assert!(lower(&spec).is_none(), "nonpositive player counter amount");
        }
    }
}
