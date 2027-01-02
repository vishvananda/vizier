use super::super::test_support::setup_battlefield_with_aura;
use super::*;
use crate::state::StackAbilityKind;
use vizier_core::ValidateDomain;

const TAP_AURA: &str = "00000000-0000-4000-8000-000000000058";
const KUDZU: &str = "51ca5965-ae39-4e51-8948-9a230a03f906";
const HAUNTING: &str = "00000000-0000-4000-8000-000000000059";
const NONTAP_DEVICE: &str = "00000000-0000-4000-8000-000000000060";
const TAP_DEVICE: &str = "00000000-0000-4000-8000-000000000061";
const WIND: &str = "00000000-0000-4000-8000-000000000110";

#[test]
fn attached_tap_trigger_uses_aura_controller_and_captures_land_controller() {
    super::inspired::source_untap_requires_a_transition_and_captures_current_controller();
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000058","name":"Rules Psychic Venom","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land becomes tapped, this Aura deals 2 damage to that land's controller.","keywords":["Enchant"],"produced_mana":null}"#,
    );
    let (mut engine, _, _, first, second) = setup_battlefield_with_aura(
        MatchId(*b"tap-trigger-test"),
        &cards,
        &[TAP_AURA],
        &[FOREST],
        (PlayerId(2), FOREST),
    );
    let aura = first[0];
    let land = second[0];
    let ObjectRole::Permanent(before) = &engine.state.objects().get(land).expect("land").role
    else {
        panic!("land permanent")
    };
    let before = before.clone();
    let mut after = before.clone();
    after.tapped = true;
    engine.state.objects_mut().get_mut(land).expect("land").role =
        ObjectRole::Permanent(after.clone());

    let rules = super::super::command::characteristic_rules(&engine.pack);
    let mut observed = Vec::new();
    super::super::permanent_tap_triggers::collect(
        &engine.state,
        &engine.pack,
        &rules,
        &super::super::permanent_tap_triggers::TapObservation {
            object: land,
            before: &before,
            after: &after,
            caused_by: engine.state.next_event,
            declaration: false,
            pending: None,
        },
        &mut observed,
    )
    .expect("tap trigger");

    let [trigger] = observed.as_slice() else {
        panic!("one tap trigger")
    };
    assert_eq!(trigger.controller, PlayerId(1));
    // The node program reads both the observed controller and the
    // tapped land. They must stay bound to the parent flow.
    let captured = [
        TypedValue::Player(PlayerId(2)),
        TypedValue::Object(ObjectReference::Live(land)),
    ];
    assert_eq!(trigger.captured, captured);
    assert_eq!(trigger.source, ObjectReference::Live(aura));

    let parent = engine.state.active_flow_address();
    let child_game = crate::state::GameInstanceId::from_index(
        u32::try_from(engine.state.instances.len()).unwrap(),
    );
    let (mut child, flow) = crate::state::GameInstanceState::new(
        child_game,
        &crate::state::TopologyDescriptor::standard_two_player(
            [PlayerId(1), PlayerId(2)],
            20_i64.into(),
        ),
    )
    .unwrap();
    child.parent = Some(crate::state::SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: crate::state::ContinuationId(1),
    });
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .status = crate::state::FlowStatus::SuspendedBySubgame { child: child_game };
    engine.state.instances.insert(child).unwrap();
    let address = crate::state::FlowAddress {
        game: child_game,
        flow,
    };
    engine.state.scheduler.active = address;
    engine.state.scheduler.runnable = [address].into();
    engine.state.scheduler.current = None;
    engine.state.validate().unwrap();
    observed.clear();
    super::super::permanent_tap_triggers::collect(
        &engine.state,
        &engine.pack,
        &rules,
        &super::super::permanent_tap_triggers::TapObservation {
            object: land,
            before: &before,
            after: &after,
            caused_by: engine.state.next_event,
            declaration: false,
            pending: None,
        },
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].address, parent);
    assert_eq!(observed[0].source, ObjectReference::Live(aura));
    assert_eq!(observed[0].captured, captured);
}

#[test]
fn artifact_tap_or_nontap_activation_creates_exactly_one_trigger() {
    let cards = format!(
        "{CARDS}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000059","name":"Rules Haunting","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"Whenever an artifact becomes tapped or a player activates an artifact's ability without {T} in its activation cost, this enchantment deals 1 damage to that artifact's controller."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000060","name":"Rules Nontap Device","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{0}: Take an extra turn after this one."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000061","name":"Rules Tap Device","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Take an extra turn after this one."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000110","name":"Rules Wind Counter Enchantment","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.\nIf a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead."}"#,
    );
    for (match_id, device) in [
        (MatchId(*b"nontap-trigger-1"), NONTAP_DEVICE),
        (MatchId(*b"tap-cost-trigger"), TAP_DEVICE),
    ] {
        let (mut engine, _, mut driver, first, _) =
            setup_battlefield(match_id, &cards, &[HAUNTING, device], &[BEARS]);
        let device = first[1];
        engine.initial_state = crate::game::share_state(engine.state.clone());

        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: device,
                    ability_ordinal: 0,
                },
            },
        );

        let triggered = engine
            .stack_objects()
            .iter()
            .copied()
            .filter_map(|object| match &engine.state.objects().get(object)?.role {
                ObjectRole::StackAbility(ability)
                    if matches!(ability.kind, StackAbilityKind::Triggered { .. }) =>
                {
                    Some(ability)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let [triggered] = triggered.as_slice() else {
            panic!("one artifact interaction trigger")
        };
        assert_eq!(triggered.captured, [TypedValue::Player(PlayerId(1))]);
    }

    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"wind-tap-test-id"),
        &cards,
        &[WIND, TAP_DEVICE],
        &[BEARS],
    );
    let device = first[1];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: device,
                ability_ordinal: 0,
            },
        },
    );
    let triggered = engine
        .stack_objects()
        .iter()
        .copied()
        .filter_map(|object| match &engine.state.objects().get(object)?.role {
            ObjectRole::StackAbility(ability)
                if matches!(ability.kind, StackAbilityKind::Triggered { .. }) =>
            {
                Some(ability)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let [triggered] = triggered.as_slice() else {
        panic!("one wind-counter trigger")
    };
    assert_eq!(
        triggered.captured,
        [
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::Live(device)),
        ]
    );
}

#[test]
fn kudzu_destroys_the_tapped_land_and_can_move_to_another_land() {
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"51ca5965-ae39-4e51-8948-9a230a03f906","name":"Kudzu","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhen enchanted land becomes tapped, destroy it. That land's controller may attach this Aura to a land of their choice.","keywords":["Enchant"],"produced_mana":null}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("Kudzu pack");
    let definitions = [KUDZU, FOREST, MOUNTAIN]
        .map(|oracle| pack.id_for_oracle(oracle).expect("fixture definition"));
    let cards = definitions
        .into_iter()
        .enumerate()
        .map(|(index, definition)| crate::PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (index == 0).then_some(1),
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"kudzu-reattach-1"),
        [5; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("attached Kudzu puzzle");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let [aura, tapped_land, next_land] = definitions.map(|definition| {
        battlefield
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .expect("battlefield fixture")
    });
    let mut driver = Driver::new();

    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: tapped_land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let [trigger] = engine.stack_objects() else {
        panic!("Kudzu tap trigger")
    };
    let trigger = *trigger;
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(trigger)
        .expect("Kudzu trigger")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(
        ability.captured,
        [
            TypedValue::Player(PlayerId(1)),
            TypedValue::Object(ObjectReference::Live(tapped_land)),
        ]
    );

    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::PassPriority,
        "resolve Kudzu".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
        panic!("Kudzu land choice: {outcome:?}")
    };
    assert!(engine.state.objects().get(tapped_land).is_none());
    assert_eq!(decision.player, PlayerId(1));
    assert!(!decision.candidates.contains(&tapped_land));
    assert!(decision.candidates.contains(&next_land));
    let view = engine.project(PlayerId(1));
    let visible = view.object_group.expect("visible Kudzu choice");
    assert_eq!(visible.minimum, 0);
    assert_eq!(visible.maximum, 1);
    assert_eq!(
        visible.prompt,
        "Choose a land to attach this Aura to, or choose none"
    );

    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(1)),
        decision
            .choose(vec![next_land])
            .expect("choose next Kudzu land"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.state.objects().get(tapped_land).is_none());
    assert_eq!(
        super::super::query::attached_object(&engine, aura),
        Some(next_land)
    );
}
