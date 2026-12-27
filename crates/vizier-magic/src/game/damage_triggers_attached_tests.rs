use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, Duration, GameInt, ObjectReference,
    RelationEndpoint, RelationKind, RelationState, RulesSource, TypedValue,
};
use vizier_content_magic::TriggerSubject;
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) fn attached_creature_damage_observes_the_recipient_and_ignores_other_creatures()
{
    const AURA: &str = "00000000-0000-4000-8000-000000000218";
    attached_damage_capture_matches_the_resolution_parameter();
    attached_damage_life_triggers_capture_controller_and_subject();
    attached_controller_damage_keeps_the_observed_subject();
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000218","name":"Generic Damage Aura","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen enchanted creature is dealt damage, destroy it.","keywords":["Enchant"]}"#,
    );
    let (mut engine, _, _, auras, creatures) = setup_battlefield(
        MatchId(*b"attached-dmg-001"),
        &cards,
        &[BEARS],
        &[BEARS, BEARS],
    );
    let aura = auras[0];
    let attached = creatures[0];
    let other = creatures[1];
    let relation_game = engine.state.root_game;
    let relation_timestamp = engine.state.next_timestamp;
    engine
        .state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game: relation_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            to: RelationEndpoint::Object(attached),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: relation_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        })
        .expect("attachment");
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(other),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Object {
                object: attached,
                amount: GameInt::new(1),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let aura_definition = engine.pack.id_for_oracle(AURA).unwrap();
    let ability_id = engine.pack.catalog().card(aura_definition).unwrap().faces[0];
    let ability = engine
        .pack
        .catalog()
        .face(ability_id)
        .unwrap()
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let trigger = ability.trigger.as_ref().unwrap();
    let mut observed = Vec::new();
    super::collect(super::Input {
        query: engine.rules_query(),
        damage: &damage,
        caused_by: engine.state.next_event,
        output: &mut observed,
        source: aura,
        controller: PlayerId(1),
        ability,
        trigger,
    })
    .expect("attached creature damage trigger");
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(aura));
    assert_eq!(observed[0].controller, PlayerId(1));
    assert_eq!(
        observed[0].captured,
        [
            TypedValue::Object(ObjectReference::Live(attached)),
            TypedValue::Integer(GameInt::new(1))
        ]
    );

    // Multiple sources in one event produce one trigger with the total received.
    // A zero assignment and damage dealt by the host do not contribute.
    let mut combined = damage.clone();
    combined.assignments.push(combined.assignments[0].clone());
    let mut outgoing = combined.assignments[0].clone();
    outgoing.source = ObjectReference::Live(attached);
    outgoing.recipients = vec![DamageRecipient::Object {
        object: other,
        amount: GameInt::new(9),
    }];
    combined.assignments.push(outgoing);
    for amount in [2, 0] {
        for assignment in &mut combined.assignments[..2] {
            assignment.recipients[0] = DamageRecipient::Object {
                object: attached,
                amount: GameInt::new(amount / 2),
            };
        }
        observed.clear();
        super::collect(super::Input {
            query: engine.rules_query(),
            damage: &combined,
            caused_by: engine.state.next_event,
            output: &mut observed,
            source: aura,
            controller: PlayerId(1),
            ability,
            trigger,
        })
        .expect("mixed received and outgoing damage");
        assert_eq!(observed.len(), usize::from(amount > 0));
        if amount > 0 {
            assert_eq!(
                observed[0].captured,
                [
                    TypedValue::Object(ObjectReference::Live(attached)),
                    TypedValue::Integer(GameInt::new(amount)),
                ]
            );
        }
    }
    let mut damage_other = damage;
    damage_other.assignments[0].recipients[0] = DamageRecipient::Object {
        object: other,
        amount: GameInt::new(1),
    };
    observed.clear();
    super::collect(super::Input {
        query: engine.rules_query(),
        damage: &damage_other,
        caused_by: engine.state.next_event,
        output: &mut observed,
        source: aura,
        controller: PlayerId(1),
        ability,
        trigger,
    })
    .expect("unattached creature damage");
    assert!(observed.is_empty());
}

pub(in crate::game) fn attached_damage_capture_matches_the_resolution_parameter() {
    let attached = vizier_core::ObjectId::from_parts(7, 1);
    let player = PlayerId(2);
    assert_eq!(
        super::attached_damage_subject_capture(vizier_rules::ValueType::Object, attached, player)
            .expect("object capture"),
        TypedValue::Object(ObjectReference::Live(attached))
    );
    assert_eq!(
        super::attached_damage_subject_capture(vizier_rules::ValueType::Player, attached, player)
            .expect("player capture"),
        TypedValue::Player(player)
    );
    assert!(
        super::attached_damage_subject_capture(vizier_rules::ValueType::Int, attached, player,)
            .is_err()
    );
}

pub(in crate::game) fn attached_damage_life_triggers_capture_controller_and_subject() {
    const SOUL_LINK: &str = "bb81aa50-49db-4743-85fc-6b4d9ed29bc6";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"bb81aa50-49db-4743-85fc-6b4d9ed29bc6","name":"Soul Link","layout":"normal","mana_cost":"{1}{W}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.\nWhenever enchanted creature is dealt damage, you gain that much life."}"#
    );
    let (mut engine, _, _, side_a, side_b) =
        setup_battlefield(MatchId(*b"soul-link-test01"), &cards, &[BEARS], &[BEARS]);
    let aura = side_a[0];
    let attached = side_b[0];
    let relation_game = engine.state.root_game;
    let relation_timestamp = engine.state.next_timestamp;
    engine
        .state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game: relation_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            to: RelationEndpoint::Object(attached),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: relation_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        })
        .expect("attachment");
    let card = engine.pack.id_for_oracle(SOUL_LINK).expect("Soul Link");
    let face_id = engine.pack.catalog().card(card).unwrap().faces[0];
    let abilities = engine
        .pack
        .catalog()
        .face(face_id)
        .unwrap()
        .abilities
        .iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .filter(|ability| ability.trigger.is_some())
        .collect::<Vec<_>>();
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![
            DamageSourceAssignment {
                source: ObjectReference::Live(attached),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: aura,
                    amount: GameInt::new(2),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            },
            DamageSourceAssignment {
                source: ObjectReference::Live(aura),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Object {
                    object: attached,
                    amount: GameInt::new(2),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            },
        ],
        prevention: Vec::new(),
    };

    for (subject, expected) in [
        (
            TriggerSubject::AttachedObject,
            vec![
                TypedValue::Player(PlayerId(1)),
                TypedValue::Integer(GameInt::new(2)),
            ],
        ),
        (
            TriggerSubject::DamageRecipientAttachedObject,
            vec![
                TypedValue::Object(ObjectReference::Live(attached)),
                TypedValue::Integer(GameInt::new(2)),
            ],
        ),
    ] {
        let ability = abilities
            .iter()
            .copied()
            .find(|ability| ability.trigger.as_ref().unwrap().subject == subject)
            .expect("Soul Link damage trigger");
        let trigger = ability.trigger.as_ref().unwrap();
        let mut observed = Vec::new();
        super::collect(super::Input {
            query: engine.rules_query(),
            damage: &damage,
            caused_by: engine.state.next_event,
            output: &mut observed,
            source: aura,
            controller: PlayerId(1),
            ability,
            trigger,
        })
        .expect("damage trigger collection");
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].captured, expected);
        assert!(crate::game::trigger_capture_schema::valid(
            ability,
            engine.pack.catalog(),
            &observed[0].captured
        ));
        let stack_ability = crate::state::StackAbilityState {
            is_copy: false,
            instance: crate::state::AbilityInstanceId(1),
            owner: PlayerId(1),
            controller: PlayerId(1),
            kind: crate::state::StackAbilityKind::Triggered {
                trigger: crate::state::TriggerId(1),
            },
            definition: ability.id,
            source: ObjectReference::Live(aura),
            captured: observed[0].captured.clone(),
            program: ability.programs.resolution.expect("life-gain resolution"),
            choices: crate::state::StackChoices::default(),
            activation_cost: None,
            source_tap_epoch: None,
            source_control_epoch: None,
            payment: crate::state::PaymentRecord {
                payments: Vec::new(),
            },
            created_by: engine.state.next_event,
        };
        let effects = crate::game::triggers::conditional_stack_effects(
            engine.rules_query(),
            &stack_ability,
            ability,
            true,
            None,
            &crate::state::StackChoices::default(),
        )
        .expect("life-gain trigger resolution");
        assert!(matches!(
            effects.as_slice(),
            [crate::game::evaluator::ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 2,
            }]
        ));
    }
}

fn attached_controller_damage_keeps_the_observed_subject() {
    const AURA: &str = "00000000-0000-4000-8000-000000003239";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000003239","name":"Generic Subject Damage Aura","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller."}"#
    );
    let (mut engine, _, _, auras, creatures) =
        setup_battlefield(MatchId(*b"attached-src-001"), &cards, &[BEARS], &[BEARS]);
    let aura = auras[0];
    let subject = creatures[0];
    let relation_game = engine.state.root_game;
    let relation_timestamp = engine.state.next_timestamp;
    engine
        .state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game: relation_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            to: RelationEndpoint::Object(subject),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: relation_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        })
        .unwrap();
    let card = engine.pack.id_for_oracle(AURA).unwrap();
    let ability = engine
        .pack
        .abilities(card)
        .into_iter()
        .find(|a| a.trigger.is_some())
        .unwrap();
    let stack = crate::state::StackAbilityState {
        is_copy: false,
        instance: crate::state::AbilityInstanceId(1),
        owner: PlayerId(1),
        controller: PlayerId(1),
        kind: crate::state::StackAbilityKind::Triggered {
            trigger: crate::state::TriggerId(1),
        },
        definition: ability.id,
        source: ObjectReference::Live(aura),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(subject)),
            TypedValue::Integer(2.into()),
        ],
        program: ability.programs.resolution.unwrap(),
        choices: crate::state::StackChoices::default(),
        activation_cost: None,
        source_tap_epoch: None,
        source_control_epoch: None,
        payment: crate::state::PaymentRecord {
            payments: Vec::new(),
        },
        created_by: engine.state.next_event,
    };
    let mut evaluation =
        crate::game::triggers::new_stack_evaluation(engine.rules_query(), &stack).unwrap();
    let chunk = crate::game::triggers::resume_stack_evaluation(
        engine.rules_query(),
        &stack,
        &mut evaluation,
        1000,
        None,
    )
    .unwrap();
    assert_eq!(
        evaluation
            .continuation
            .state
            .captures
            .get(&vizier_rules::DAMAGE_SOURCE_CAPTURE),
        Some(&crate::state::EvaluationValue::Object(
            ObjectReference::Live(subject)
        )),
        "{:?}",
        engine.pack.catalog().program(stack.program)
    );
    assert!(
        matches!(
            chunk.effects.as_slice(),
            [crate::game::evaluator::ProgramEffect::Damage {
                target: crate::state::TargetRef::Player(PlayerId(2)),
                amount: 2
            }]
        ),
        "{:?}",
        chunk.effects
    );
}
