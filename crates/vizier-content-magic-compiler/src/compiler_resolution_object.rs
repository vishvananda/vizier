use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, SelectorKind, ValueType,
};

use crate::{AbilityKind, EffectSpec, TriggerEffect, TriggerPlayer};

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered {
        return None;
    }
    let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::ResolutionObjectHasSubtype(subtype),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let (proposal, amount_value) = match effect.as_ref() {
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        } => (ProposalKind::Damage, *amount),
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
        } => (ProposalKind::LifeChange, *amount),
        _ => return None,
    };
    Some(conditional_player_change(subtype, proposal, amount_value))
}

fn conditional_player_change(
    subtype_value: &str,
    proposal: ProposalKind,
    amount_value: i64,
) -> Program {
    let player = Register::new(0, ValueType::Player);
    let resolution_objects = Register::new(1, ValueType::ObjectSet);
    let subtype = Register::new(2, ValueType::Subtype);
    let matching = Register::new(3, ValueType::ObjectSet);
    let matching_object = Register::new(4, ValueType::Object);
    let amount = Register::new(5, ValueType::Int);
    let proposal_capability = match proposal {
        ProposalKind::Damage => Capability::DamageProposal,
        ProposalKind::LifeChange => Capability::LifeChangeProposal,
        _ => unreachable!("conditional player change only supports life and damage"),
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, resolution_objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            proposal_capability,
        ]),
        operations: vec![
            Operation::ConstSubtype {
                out: subtype,
                value: subtype_value.to_owned(),
            },
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![resolution_objects, subtype],
                maximum: 1,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ForEach {
                collection: matching,
                item: matching_object,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: proposal,
                    inputs: vec![player, amount],
                }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AbilityAst;

    #[test]
    fn conditional_resolution_object_program_is_typed_and_bounded() {
        let program = conditional_player_change("Island", ProposalKind::Damage, 3);
        let ruleset = crate::default_ruleset().expect("ruleset");
        ruleset.verify(&program).expect("verified program");
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ConstSubtype { value, .. },
                Operation::Select { maximum: 1, .. },
                Operation::ConstInt { value: 3, .. },
                Operation::ForEach { maximum: 1, .. },
                Operation::Return,
            ] if value == "Island"
        ));
    }

    #[test]
    fn upkeep_sacrifice_followup_uses_the_selected_resolution_object() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-0000000000a1","name":"Any Djinn","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Creature — Djinn","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice a land. If you sacrifice an Island this way, this creature deals 3 damage to you.","power":"5","toughness":"6","keywords":["Flying"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .expect("conditional sacrifice followup");
        let ability = &compiled.abilities[0];

        assert!(matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if matches!(
                    &trigger.resolution_sacrifice,
                    Some(crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                        predicate: crate::TargetSpecPredicate::PermanentTypes(types),
                        effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
                        ..
                    }) if types == &[crate::PermanentType::Land]
                ) && matches!(
                    effects.as_slice(),
                    [crate::EffectSpec::Conditional {
                        condition: crate::EffectCondition::ResolutionObjectHasSubtype(subtype),
                        effect,
                        otherwise: None,
                    }]
                        if subtype == "Island"
                            && matches!(effect.as_ref(), crate::EffectSpec::TriggerPlayerChange {
                                effect: crate::TriggerEffect::DealDamage {
                                    player: crate::TriggerPlayer::AbilityController,
                                    amount: 3,
                                },
                            })
                )
        ));
        assert_eq!(
            ability
                .program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            [
                vizier_rules::ValueType::Player,
                vizier_rules::ValueType::ObjectSet,
            ]
        );
        ruleset.verify(&ability.program).expect("verified program");

        for (effect, proposal) in [
            (
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: 7,
                },
                ProposalKind::Damage,
            ),
            (
                TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: 7,
                },
                ProposalKind::LifeChange,
            ),
        ] {
            let mut sibling = ability.spec.clone();
            sibling.effects = vec![EffectSpec::Conditional {
                condition: crate::EffectCondition::ResolutionObjectHasSubtype("Forest".into()),
                effect: Box::new(EffectSpec::TriggerPlayerChange { effect }),
                otherwise: None,
            }];
            assert_eq!(
                sibling.referenced_subtypes().collect::<Vec<_>>(),
                ["Forest"]
            );
            let program = lower_effects(&sibling).expect("conditional sibling");
            assert_eq!(program, conditional_player_change("Forest", proposal, 7));
            ruleset.verify(&program).expect("verified sibling");
            let EffectSpec::Conditional { otherwise, .. } = &mut sibling.effects[0] else {
                unreachable!("conditional sibling")
            };
            *otherwise = Some(Box::new(EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: 1,
                },
            }));
            assert!(
                lower_effects(&sibling).is_none(),
                "unsupported else must fail closed"
            );
        }
    }
}
