use super::default_ruleset;

#[test]
fn damage_to_player_schedules_independently_cancellable_life_loss() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000403","name":"Generic Venomous Creature","layout":"normal","mana_cost":"{G}","type_line":"Creature — Snake","oracle_text":"Whenever this creature deals damage to a player, that player loses 1 life at the beginning of their next draw step unless they pay {1} before that draw step.","power":"1","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("cancellable delayed life loss");
    assert_eq!(compiled.abilities.len(), 2);
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("damage trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_eq!(
        trigger.object_filter,
        Some(crate::TargetSpecPredicate::Player)
    );
    assert!(compiled.abilities[0].spec.effects.is_empty());
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ConstScheduleBoundary {
                    value: vizier_rules::ScheduleBoundaryKind {
                        step: vizier_rules::ScheduleStep::Draw,
                        player: Some(vizier_rules::DurationPlayer::EffectController),
                    },
                    ..
                }
            ))
    );
    assert_eq!(
        compiled.abilities[0].link.as_ref().unwrap().group,
        compiled.abilities[1].link.as_ref().unwrap().group
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::ScheduleCancellableProgram,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
}
