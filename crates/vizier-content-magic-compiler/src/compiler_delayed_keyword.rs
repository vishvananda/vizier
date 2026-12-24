#[cfg(test)]
mod tests {
    use crate::{AbilityZone, GrantedKeyword, TriggerControllerScope, TriggerStep};

    fn compile_card(text: &str, type_line: &str) -> crate::CompiledCard {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a48",
            "name": "Generic Delayed Ability Source",
            "layout": "normal",
            "mana_cost": "{3}",
            "type_line": type_line,
            "power": "2",
            "toughness": "3",
            "oracle_text": text,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics))
    }

    #[test]
    fn step_target_keyword_clause_is_composed_from_typed_parts() {
        let clause = "At the beginning of your upkeep, target non-Wall creature an opponent controls gains forestwalk until your next upkeep.";
        let card = compile_card(clause, "Creature");
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().expect("trigger");
        assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        let crate::TargetSpecPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } = &ability.spec.targets[0].predicate
        else {
            panic!("target predicate")
        };
        assert_eq!(*domain, vizier_content_magic::TargetObjectDomain::Permanent);
        let vizier_rules::ObjectPredicate::All(parts) = predicate else {
            panic!("combined filter")
        };
        assert!(parts.contains(&vizier_rules::ObjectPredicate::CardTypes(
            crate::PermanentType::Creature.runtime_bit()
        )));
        assert!(parts.iter().any(|part| matches!(part,
            vizier_rules::ObjectPredicate::ControlledByOpponentOf(index)
                if inputs.get(usize::from(*index)) == Some(&crate::TargetSpecPredicateInput::Controller))));
        assert!(parts.iter().any(|part| matches!(part,
            vizier_rules::ObjectPredicate::Not(inner)
                if matches!(inner.as_ref(), vizier_rules::ObjectPredicate::Subtype(index)
                    if inputs.get(usize::from(*index)) == Some(&crate::TargetSpecPredicateInput::Subtype("Wall".to_owned()))))));
        assert_keyword(
            ability,
            GrantedKeyword::Forestwalk,
            &vizier_rules::DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Upkeep,
            },
        );
    }

    #[test]
    fn beginning_of_combat_source_keyword_uses_the_same_typed_axes() {
        let clause = "At the beginning of combat on your turn, this creature gains banding until end of combat.";
        let card = compile_card(clause, "Creature");
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().expect("trigger");
        assert_eq!(trigger.step, Some(TriggerStep::BeginningOfCombat));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert!(ability.spec.targets.is_empty());
        assert_keyword(
            ability,
            GrantedKeyword::Banding,
            &vizier_rules::DurationKind::UntilEndOfCombat,
        );
    }

    fn assert_keyword(
        ability: &crate::CompiledAbility,
        keyword: GrantedKeyword,
        duration: &vizier_rules::DurationKind,
    ) {
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ConstDuration { value, .. } if value == duration)));
        assert!(ability.continuous_programs.iter().any(|program| {
            match crate::decode_static_operation(program) {
                Ok(crate::StaticOperation::GrantKeyword { keyword: actual, .. }) => actual == keyword,
                Ok(crate::StaticOperation::GrantCapturedKeyword { keyword_capture, .. }) => {
                    ability.program.operations.iter().any(|op| matches!(op,
                        vizier_rules::Operation::Capture { capture_tag, value }
                            if *capture_tag == keyword_capture && ability.program.operations.iter().any(|constant| matches!(constant,
                                vizier_rules::Operation::ConstInt { out, value: tag } if out == value && *tag == keyword.runtime_tag()))))
                }
                _ => false,
            }
        }));
        assert!(ability.verification.worst_case_work > 0);
    }

    #[test]
    fn target_pump_sacrifices_keep_typed_delayed_bindings() {
        let card = compile_card(
            "{3}, {T}: Target creature you control gets +3/+3 until end of turn. Its controller sacrifices it at the beginning of the next end step.",
            "Artifact",
        );
        let ability = &card.abilities[0];
        assert!(
            ability
                .spec
                .activation
                .as_ref()
                .expect("activation")
                .taps_source
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::UntilEndOfTurn,
                ..
            }
        )));
        assert!(ability.continuous_programs.iter().any(|program| matches!(
            crate::decode_static_operation(program),
            Ok(crate::StaticOperation::ModifyConstantPowerToughness {
                power: 3,
                toughness: 3,
                ..
            })
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ConstScheduleBoundary { value, .. }
                if *value == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End))));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));

        let child = &card.abilities[1];
        assert_eq!(
            ability.link.as_ref().unwrap().group,
            child.link.as_ref().unwrap().group
        );
        assert!(child.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                ..
            }
        )));

        let source = r#"{"oracle_id":"a1f6df2a-fc97-44d4-a0d1-902d8df94002","name":"Kjeldoran Elite Guard","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Soldier","oracle_text":"{T}: Target creature gets +2/+2 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat.","power":"2","toughness":"2"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("combat-only pump");
        let [activated, child] = compiled.abilities.as_slice() else {
            panic!("activation and its delayed trigger")
        };
        assert_eq!(
            activated.link.as_ref().unwrap().group,
            child.link.as_ref().unwrap().group
        );
        assert!(activated.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )));
        let trigger = child.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, None);
        // The created ability sacrifices its source as a printed one does.
        assert!(child.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SacrificeObject,
                ..
            }
        )));
        let activation = activated.spec.activation.as_ref().expect("activation");
        assert_eq!(activation.timing, crate::ActivationTiming::Combat);
        assert!(activation.taps_source);
    }

    #[test]
    fn target_death_source_destroy_compiles_without_card_identity_dispatch() {
        let card = compile_card(
            "{2}, {T}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact.",
            "Artifact",
        );
        let ability = &card.abilities[0];
        assert!(
            ability
                .spec
                .activation
                .as_ref()
                .expect("activation")
                .taps_source
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert_keyword(
            ability,
            GrantedKeyword::Islandwalk,
            &vizier_rules::DurationKind::UntilEndOfTurn,
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )));
        let child = &card.abilities[1];
        let trigger = child.spec.trigger.as_ref().expect("delayed trigger");
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(AbilityZone::Graveyard));
        assert!(child.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            }
        )));
        source_leaves_delayed_target_destroy_keeps_no_regeneration_typed();
    }

    fn source_leaves_delayed_target_destroy_keeps_no_regeneration_typed() {
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000987","name":"Generic Source Release Barge","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{3}: Target creature gains islandwalk until end of turn. When this artifact leaves the battlefield this turn, destroy that creature. A creature destroyed this way can't be regenerated."}"#,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("source-release schedule");
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert_keyword(
            ability,
            GrantedKeyword::Islandwalk,
            &vizier_rules::DurationKind::UntilEndOfTurn,
        );
        let child = &compiled.abilities[1];
        let trigger = child.spec.trigger.as_ref().expect("delayed trigger");
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, None);
        assert!(child.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            }
        )));
        assert!(child.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::DestroyObject, inputs, .. }
                if child.program.operations.iter().any(|value| matches!(value,
                    vizier_rules::Operation::ConstBool { out, value: false } if inputs.get(1) == Some(out))))));
        let program = &ability.program;
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                ..
            }
        )));
    }

    #[test]
    fn target_sacrifice_and_mutual_sacrifice_keep_typed_delayed_bindings() {
        let card = compile_card(
            "{U}{U}: Target creature you control gains flying until end of turn. Sacrifice it at the beginning of the next end step.",
            "Creature",
        );
        let sacrifice = &card.abilities[0];
        assert_eq!(sacrifice.spec.targets.len(), 1);
        assert_keyword(
            sacrifice,
            GrantedKeyword::Flying,
            &vizier_rules::DurationKind::UntilEndOfTurn,
        );
        assert!(sacrifice.program.operations.iter().any(|op| matches!(op,
            vizier_rules::Operation::ConstScheduleBoundary { value, .. }
                if *value == vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End))));
        assert!(sacrifice.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));

        let child = &card.abilities[1];
        assert_eq!(
            sacrifice.link.as_ref().unwrap().group,
            child.link.as_ref().unwrap().group
        );
        assert!(child.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::BatchSacrifice,
                ..
            }
        )));

        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Mutual Mount","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Horse","oracle_text":"Flying\n{T}: Target creature you control with toughness 2 or less gets +1/+1 and gains flying until end of turn. When this creature leaves the battlefield this turn, sacrifice that creature. When the creature leaves the battlefield this turn, sacrifice this creature.","power":"1","toughness":"1","keywords":["Flying"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("mutual schedule");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("primary and linked definitions")
        };
        assert_eq!(
            primary
                .program
                .operations
                .iter()
                .filter(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                        ..
                    }
                ))
                .count(),
            2
        );
        // Either registration binds the same pair. Only a surviving object
        // controlled by the linked trigger's controller can be sacrificed.
        let [first, second, controller] = linked.program.parameters.as_slice() else {
            panic!("paired object and controller parameters")
        };
        assert!(matches!(
            linked.program.operations.as_slice(),
            [
                vizier_rules::Operation::Select {
                    out: candidates,
                    selector: vizier_rules::SelectorKind::ObjectsFromPair,
                    inputs: pair,
                    ..
                },
                vizier_rules::Operation::Select {
                    out: eligible,
                    selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                    inputs: filter,
                    ..
                },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::BatchSacrifice,
                    inputs,
                    ..
                },
                vizier_rules::Operation::Return,
            ] if pair.as_slice() == [*first, *second]
                && filter.as_slice() == [*candidates, *controller]
                && inputs.as_slice() == [*eligible]
        ));
    }

    #[test]
    fn clause_lowers_to_typed_temporary_keyword_and_scheduled_destroy() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000040","name":"Rules Giant","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Giant","oracle_text":"{T}: Target creature you control with toughness less than this creature's power gains flying until end of turn. Destroy that creature at the beginning of the next end step.","power":"3","toughness":"4"}"#;
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_json_line(source, &ruleset)
            .expect("scheduled keyword");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected primary and linked definitions");
        };
        assert!(
            primary
                .spec
                .activation
                .as_ref()
                .expect("activation")
                .taps_source
        );
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ConstDuration {
                value: vizier_rules::DurationKind::UntilEndOfTurn,
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ConstScheduleBoundary {
                value: vizier_rules::ScheduleBoundaryKind {
                    step: vizier_rules::ScheduleStep::End,
                    player: None
                },
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert!(
            primary
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert!(
            primary
                .referenced_keywords()
                .any(|keyword| keyword == GrantedKeyword::Flying)
        );
        let [keyword] = primary.continuous_programs.as_slice() else {
            panic!("one flying contribution")
        };
        assert!(keyword.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::GrantKeyword,
                ..
            }
        )));
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            }
        )));
        assert_eq!(
            linked
                .spec
                .trigger
                .as_ref()
                .and_then(|trigger| trigger.step),
            Some(crate::TriggerStep::End)
        );
    }
}
