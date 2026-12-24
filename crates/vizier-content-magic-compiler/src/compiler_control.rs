use std::collections::BTreeSet;

use crate::compiler_continuous_captures::target_controller_effect_captures;
use crate::{AbilitySpec, EffectSpec};
#[cfg(test)]
use crate::{PermanentType, TargetSpecPredicate};
use vizier_rules::{
    ActionKind, Capability, CapturedRuleKind, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, ValueType,
};
#[cfg(test)]
use vizier_rules::{DurationCharacteristic, DurationComparison};
#[cfg(test)]
use vizier_rules::{DurationCondition, DurationObject, DurationPlayer};

pub(super) fn lower_control_target_forgoing_combat_damage(spec: &AbilitySpec) -> Option<Program> {
    if spec.effects.as_slice() != [EffectSpec::ControlTargetForgoingCombatDamage] {
        return None;
    }
    let duration = spec
        .duration
        .clone()
        .map(crate::compiler_continuous_effect::duration_kind)?;
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let source = Register::new(3, ValueType::Object);
    let controller_target = Register::new(4, ValueType::Target);
    let duration_register = Register::new(5, ValueType::Duration);
    let source_target = Register::new(6, ValueType::Target);
    let assignment_rule = Register::new(7, ValueType::CapturedRule);
    let assignment_duration = Register::new(8, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, ability, controller, source],
        captures: {
            let mut captures = target_controller_effect_captures();
            captures.push(vizier_rules::CaptureSpec {
                tag: 2,
                kind: vizier_rules::CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            });
            captures
        },
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 2,
                value: controller,
            },
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: controller_target,
                input: controller,
            },
            Operation::Capture {
                capture_tag: 0,
                value: target,
            },
            Operation::Capture {
                capture_tag: 1,
                value: controller_target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            // "If you do, this creature assigns no combat damage this turn":
            // the whole program only applies once the controller accepts, so
            // the source keeps attacking and deals no combat damage instead.
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ConstCapturedRule {
                out: assignment_rule,
                value: CapturedRuleKind::AssignsNoCombatDamage,
            },
            Operation::ConstDuration {
                out: assignment_duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![assignment_rule, source_target, assignment_duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::{
        CapturedRuleKind, DurationCharacteristic, DurationComparison, DurationCondition,
        DurationObject, DurationPlayer, Operation, PermanentType, TargetSpecPredicate,
    };

    fn assert_spell_borrow_uses_the_shared_control_contract_and_round_trips() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000152","name":"Generic Command","layout":"normal","mana_cost":"{3}{U}","type_line":"Instant","oracle_text":"Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn. When you lose control of the creature, tap it."}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("borrow spell");
        let primary = compiled
            .abilities
            .iter()
            .find(|ability| ability.intrinsic)
            .expect("primary spell ability");
        assert!(primary.spec.effects.is_empty());
        assert_eq!(primary.continuous_programs.len(), 2);
        assert_eq!(primary.spec.kind, crate::AbilityKind::Spell);
        assert!(compiled.abilities.iter().any(|ability| {
            ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::ControllerChanged)
        }));

        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "rules text errors: {:?}",
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            "Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn. When you lose control of the creature, tap it."
        );
    }

    #[test]
    fn source_control_clause_lowers_to_typed_controller_contribution() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000149","name":"Generic Artifact Keeper","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Human","oracle_text":"{3}{R}{R}, {T}: Gain control of target artifact for as long as you control this creature.","power":"1","toughness":"1"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("generic control card");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one activated ability")
        };
        let expected = vec![DurationCondition::ObjectControlledBy {
            object: DurationObject::Source,
            player: DurationPlayer::EffectController,
        }];
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::WhileConditions(conditions),
                ..
            } if conditions == &expected
        )));
        assert_eq!(
            ability
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [Ok(crate::StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1,
            })]
        );
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        crate::compiler_temporary_control::tests::temporary_control_is_typed_and_round_trips_with_scry();
        assert_borrow_clause_compiles_with_delayed_controller_change();
        assert_spell_borrow_uses_the_shared_control_contract_and_round_trips();
        assert_unblocked_land_control_trigger_compiles_without_card_identity();
        assert_scarwood_control_clauses_preserve_payment_and_tapped_duration();
        assert_control_duration_conditions_render_in_oracle_order();
        crate::compiler_temporary_control::tests::temporary_control_and_optional_wicked_role_share_spell_targets();
    }

    fn assert_unblocked_land_control_trigger_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000151","name":"Generic Orc Squatter","layout":"normal","mana_cost":"{4}{R}","type_line":"Creature — Orc","oracle_text":"Whenever this creature attacks and isn't blocked, you may gain control of target land defending player controls for as long as you control this creature. If you do, this creature assigns no combat damage this turn.","power":"2","toughness":"3"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("unblocked land-control trigger");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
            .expect("unblocked land-control ability");
        assert!(matches!(
            ability.spec.targets.as_slice(),
            [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
                predicate: TargetSpecPredicate::DefendingPlayerPermanentTypes(types),
                minimum: 1,
                maximum: 1,
                distinct: true,
                ..
            }] if types == &vec![PermanentType::Land]
        ));
        // The controller's "you may" is typed, not inferred from the shape of
        // an unconditional continuous effect.
        assert!(holds(&ability.program.operations, &|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                continuation_slot: None,
                ..
            }
        )));
        // "If you do, this creature assigns no combat damage this turn" keeps
        // the source attacking instead of removing it from combat.
        assert!(holds(&ability.program.operations, &|operation| matches!(
            operation,
            Operation::ConstCapturedRule {
                value: CapturedRuleKind::AssignsNoCombatDamage,
                ..
            }
        )));
        assert!(!holds(&ability.program.operations, &|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ChangeCombatMembership,
                ..
            }
        )));
        assert_eq!(ability.continuous_programs.len(), 1);
    }

    /// Whether an operation of the program or of its branches matches.
    fn holds(operations: &[Operation], wanted: &dyn Fn(&Operation) -> bool) -> bool {
        operations.iter().any(|operation| {
            wanted(operation)
                || vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .any(|block| holds(block, wanted))
        })
    }

    fn assert_control_duration_conditions_render_in_oracle_order() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000153","name":"Generic Sea Keeper","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Creature — Merfolk","oracle_text":"{T}: Gain control of target creature whose controller controls an Island for as long as you control this creature and this creature remains tapped.","power":"2","toughness":"3"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("conditional control card");
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "rules text errors: {:?}",
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            "{T}: Gain control of target creature whose controller controls an Island for as long as you control this creature and this creature remains tapped."
        );
    }

    #[test]
    fn tapped_source_and_relative_power_clause_lowers_to_typed_control() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000150","name":"Generic Sea Keeper","layout":"normal","mana_cost":"{1}{U}{U}","type_line":"Creature — Human","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Gain control of target creature with power less than or equal to this creature's power for as long as this creature remains tapped and that creature's power remains less than or equal to this creature's power.","power":"2","toughness":"3"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("conditional control card");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("node activation");
        assert!(ability.spec.effects.is_empty());
        let expected = vec![
            DurationCondition::ObjectIsTapped {
                object: DurationObject::Source,
            },
            DurationCondition::CompareCharacteristics {
                left_object: DurationObject::Affected,
                left: DurationCharacteristic::Power,
                comparison: DurationComparison::LessThanOrEqual,
                right_object: DurationObject::Source,
                right: DurationCharacteristic::Power,
            },
        ];
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::WhileConditions(conditions),
                ..
            } if conditions == &expected
        )));
        assert_eq!(
            ability
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [Ok(crate::StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1,
            })]
        );
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    }

    fn assert_borrow_clause_compiles_with_delayed_controller_change() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000151","name":"Generic Unseen Borrower","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human Wizard","oracle_text":"{1}{U}, {T}: Untap target artifact an opponent controls and gain control of it until end of turn. It gains haste until end of turn. When you lose control of the artifact, tap it.","power":"1","toughness":"1"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("borrow ability");
        assert_eq!(compiled.abilities.len(), 2);
        let primary = compiled
            .abilities
            .iter()
            .find(|ability| ability.intrinsic)
            .expect("primary ability");
        assert_eq!(primary.continuous_programs.len(), 2);
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::TapState,
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )));
        let linked = compiled
            .abilities
            .iter()
            .find(|ability| !ability.intrinsic)
            .expect("delayed linked ability");
        assert_eq!(
            linked.spec.trigger.as_ref().expect("linked trigger").event,
            crate::TriggerEventKind::ControllerChanged
        );
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::TapState,
                ..
            }
        )));
    }

    fn assert_scarwood_control_clauses_preserve_payment_and_tapped_duration() {
        use vizier_rules::{DurationKind, Operation};
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Scarwood Controllers","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Human","oracle_text":"{2}{G}, {T}: Unless an opponent pays {2}, gain control of target artifact for as long as this creature remains on the battlefield.\n{T}: For as long as this creature remains tapped, gain control of target creature of an opponent's choice they control.","power":"2","toughness":"2"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Scarwood control clauses");
        let [payment, tapped] = compiled.abilities.as_slice() else {
            panic!("two control activations");
        };
        assert!(payment.spec.effects.is_empty() && tapped.spec.effects.is_empty());
        assert!(payment.program.operations.iter().any(|op| matches!(
            op, Operation::If { then_operations, else_operations, .. } if else_operations.is_empty()
                && then_operations.iter().any(|step| matches!(step, Operation::ConstDuration { value: DurationKind::WhileSource, .. }))
        )));
        assert!(tapped.program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstDuration {
                value: DurationKind::WhileSourceRemainsTapped,
                ..
            }
        )));
        let payment_stage = payment
            .spec
            .resolution_payment
            .as_ref()
            .expect("opponent payment stage");
        assert!(matches!(
            (
                &payment_stage.cost,
                payment_stage.payer,
                payment_stage.effect_on,
                payment_stage.repetition,
            ),
            (
                crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr { symbols }),
                crate::TriggerPlayer::FirstWillingOpponent,
                crate::ResolutionPaymentOutcome::Declined,
                crate::ResolutionPaymentRepetition::Once,
            ) if symbols == &[crate::ManaSymbol::Generic(2)]
        ));
        assert!(
            payment
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );

        assert_eq!(
            tapped.spec.targets[0].chooser,
            crate::TargetChooser::OpponentChosenByAbilityController
        );
        assert!(matches!(
            &tapped.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentCharacteristics {
                controller: crate::TargetSpecControllerRelation::OpponentOfSourceController,
                required_types,
                ..
            } if required_types.as_slice() == [crate::PermanentType::Creature]
        ));

        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog =
            crate::build_catalog(vec![compiled.clone()], &linked_ruleset).expect("control catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "rules text errors: {:?}",
            report.errors
        );
        let rendered = report.plain_text(&catalog).expect("rules text");
        let oracle =
            serde_json::from_str::<serde_json::Value>(source).expect("source json")["oracle_text"]
                .as_str()
                .expect("oracle text")
                .to_owned();
        assert_eq!(rendered, oracle);
    }
}
