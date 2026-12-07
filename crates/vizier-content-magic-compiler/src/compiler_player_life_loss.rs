//! Targeted life loss and the ordered life-loss/life-gain rider.

use std::collections::BTreeSet;

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    TargetSpecPredicate,
};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

#[path = "compiler_player_life_loss_opponents.rs"]
mod opponents;

fn effects(amount: NumberExpr, gains_life: bool) -> Vec<EffectSpec> {
    let mut effects = vec![EffectSpec::LoseLife {
        amount: amount.clone(),
        recipient: EffectRecipient::Target,
    }];
    if gains_life {
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount,
            recipient: EffectRecipient::AbilityController,
        }));
    }
    effects
}

pub(super) fn spell(
    amount: NumberExpr,
    gains_life: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            effects(amount, gains_life),
            None,
        ),
        "spell.target_player_loses_life",
        if gains_life {
            "life.targeted_loss_and_controller_gain"
        } else {
            "life.targeted_loss"
        },
    )
}

pub(crate) fn activated(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    predicate: TargetSpecPredicate,
    amount: NumberExpr,
    gains_life: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![one(predicate)],
            mode_choice: None,
            effects: effects(amount, gains_life),
            duration: None,
        },
        "activated.target_player_loses_life",
        if gains_life {
            "life.targeted_loss_and_controller_gain"
        } else {
            "life.targeted_loss"
        },
    )
}

pub(crate) fn controller_draw(
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    use crate::{AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerSubject};

    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(crate::compiler_class::trigger(
                TriggerEventKind::DrawCard,
                TriggerControllerScope::SourceController,
                TriggerSubject::Any,
            )),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![one(predicate)],
            mode_choice: None,
            effects: effects(NumberExpr::Constant(amount), true),
            duration: None,
        },
        "trigger.draw_card",
        "life.targeted_loss_and_controller_gain",
    )
}

pub(crate) fn source_entry(
    predicate: TargetSpecPredicate,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_targets(
            crate::compiler_triggers::entry_damage::entry_trigger(None),
            vec![one(predicate)],
            effects(NumberExpr::Constant(amount), true),
        ),
        "trigger.source_enters",
        "life.targeted_loss_and_controller_gain",
    )
}

fn lower(amount: &NumberExpr, gains_life: bool) -> Program {
    let target = Register::new(0, ValueType::Player);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let positive = Register::new(3, ValueType::Int);
    let negative = Register::new(4, ValueType::Int);
    let mut parameters = vec![target];
    if gains_life {
        parameters.extend([controller, ability]);
    }
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    match amount {
        NumberExpr::Constant(value) => operations.push(Operation::ConstInt {
            out: positive,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(positive),
        _ => unreachable!("unsupported life-loss amount is rejected before lowering"),
    }
    operations.push(Operation::CheckedNegate {
        out: negative,
        input: positive,
    });
    let amount = vizier_content_text::IntegerOperand::Parameter;
    operations.extend(vizier_content_text::life_change_operations(
        target, negative, amount,
    ));
    if gains_life {
        operations.extend(vizier_content_text::life_change_operations(
            controller, positive, amount,
        ));
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::LifeChangeProposal,
        ]),
        operations,
    }
}

/// A triggered life loss uses the resolving source's current or last-known power.
pub(super) fn lower_source_power() -> Program {
    use vizier_rules::{CaptureKind, CaptureSpec, QueryKind};
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Player);
    let power = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let nonnegative = Register::new(4, ValueType::Int);
    let loss = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, target],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: nonnegative,
                left: power,
                right: zero,
            },
            Operation::CheckedNegate {
                out: loss,
                input: nonnegative,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![target, loss],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_single(amount: &NumberExpr, recipient: EffectRecipient) -> Option<Program> {
    match recipient {
        EffectRecipient::Target => Some(lower(amount, false)),
        EffectRecipient::OpponentsOfAbilityController => opponents::lower(amount, false),
        EffectRecipient::AllPlayers => opponents::lower(amount, true),
        _ => None,
    }
}

pub(super) fn lower_composed(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = opponents::lower_group(spec) {
        return Some(program);
    }
    if !matches!(
        spec.kind,
        AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered
    ) {
        return None;
    }
    let [
        EffectSpec::LoseLife {
            amount: loss,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: gain,
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (loss == gain).then(|| {
        let mut program = lower(loss, true);
        if spec.kind == AbilityKind::Triggered {
            program.kind = ProgramKind::TriggerResolution;
        }
        program
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::default_ruleset;
    use vizier_rules::ProposalKind;

    #[test]
    fn triggered_opponent_drain_lowers_both_life_changes() {
        let ruleset = default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000992",
            "name": "Generic Draw Drain", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "3",
            "oracle_text": "Whenever you draw a card, target opponent loses 1 life and you gain 1 life.",
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.kind, AbilityKind::Triggered);
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::OpponentPlayer
        );
        assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
        let target = ability.program.parameters[0];
        let controller = ability.program.parameters[1];
        let changes = ability
            .program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs,
                } = operation
                {
                    Some(inputs[0])
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(changes, [target, controller]);
        let cards = vec![compiled];
        let ruleset = crate::ruleset_for_cards(&ruleset, &cards).unwrap();
        let catalog = crate::build_catalog(cards, &ruleset).unwrap();
        crate::catalog_ability_shapes(&catalog).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            source["oracle_text"].as_str().unwrap()
        );
    }

    pub(crate) fn assertions() {
        target_player_loss_and_gain_compile_to_ordered_life_proposals();
        activated_life_loss_retains_additional_costs();
    }

    fn activated_life_loss_retains_additional_costs() {
        let ruleset = default_ruleset().expect("ruleset");
        for clause in [
            "Target player loses 1 life.",
            "Target player loses 1 life and you gain 1 life.",
        ] {
            for tap in ["", "{T}, "] {
                let text = format!("{{1}}{{B}}, {tap}Sacrifice a creature: {clause}");
                let source = serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-000000000991",
                    "name": "Generic Sacrifice Life Effect", "layout": "normal",
                    "type_line": "Creature — Cleric", "power": "1", "toughness": "1",
                    "oracle_text": text,
                });
                let compiled =
                    crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect(&text);
                let ability = &compiled.abilities[0];
                assert!(
                    matches!(
                        ability.spec.additional_costs.as_slice(),
                        [crate::AdditionalCostSpec::Sacrifice(
                            TargetSpecPredicate::PermanentTypes(types)
                        )] if types == &[crate::PermanentType::Creature]
                    ),
                    "{text}"
                );
                let activation = ability.spec.activation.as_ref().expect("activation");
                assert_eq!(activation.taps_source, !tap.is_empty(), "{text}");
                assert_eq!(
                    activation.mana_cost.as_ref().expect("mana cost").symbols,
                    vec![
                        crate::ManaSymbol::Generic(1),
                        crate::ManaSymbol::Kind(crate::ManaKind::Black)
                    ],
                    "{text}"
                );
                assert!(
                    matches!(
                        ability.spec.targets.as_slice(),
                        [target] if target.minimum == 1 && target.maximum == 1
                            && target.predicate == TargetSpecPredicate::Player
                    ),
                    "{text}"
                );
                let cards = vec![compiled];
                let linked = crate::ruleset_for_cards(&ruleset, &cards).expect("linked ruleset");
                let catalog = crate::build_catalog(cards, &linked).expect("catalog");
                crate::catalog_ability_shapes(&catalog).expect("artifact-valid sacrifice cost");
            }
        }
    }

    fn target_player_loss_and_gain_compile_to_ordered_life_proposals() {
        let ruleset = default_ruleset().expect("ruleset");
        for (text, gain) in [
            ("Target player loses 1 life.", false),
            ("Target player loses 4 life and you gain 4 life.", true),
            ("Target player loses X life and you gain X life.", true),
            ("{T}: Target player loses 1 life.", false),
            ("{1}{B}, {T}: Target player loses 1 life.", false),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000991",
                "name": "Generic Life Probe", "layout": "normal",
                "type_line": "Creature — Cleric", "power": "1", "toughness": "1",
                "oracle_text": text,
            });
            let compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect(text);
            let program = &compiled.abilities[0].program;
            let proposals = program
                .operations
                .iter()
                .filter(|op| {
                    matches!(
                        op,
                        Operation::ProposeEvent {
                            kind: ProposalKind::LifeChange,
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(proposals, if gain { 2 } else { 1 }, "{text}");
            assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::CheckedNegate { .. }))
            );
        }
    }
}
