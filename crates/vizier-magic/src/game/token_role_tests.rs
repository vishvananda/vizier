#[path = "token_creation_batch_tests.rs"]
mod batch_tests;
#[path = "token_monster_tests.rs"]
mod monster_tests;
#[path = "token_young_hero_player_view_tests.rs"]
mod young_hero_player_view_tests;
#[path = "token_young_hero_tests.rs"]
mod young_hero_tests;
use super::super::evaluator::ProgramEffect;
use super::super::test_support::{Driver, change_power_toughness};
use super::*;
use crate::CardPack;
use crate::state::{
    CauseRef, CommittedEvent, EventProvenance, MagicEventKind, ObjectReference, RuleTag,
    RulesSource, TargetRef, VisibilityScope,
};
use vizier_core::{CheckedI64, MatchId, PlayerId};

fn fixture() -> (MagicEngine, ObjectId) {
    let mut lines = Vec::new();
    for (i, (name, types, text)) in [
        ("Generic Subject", "Creature", "Flying"),
        (
            "Generic Cursed",
            "Sorcery",
            "Create a Cursed Role token attached to target creature.",
        ),
        (
            "Generic Royal",
            "Sorcery",
            "Create a Royal Role token attached to target creature you control.",
        ),
        (
            "Generic Wicked",
            "Sorcery",
            "Create a Wicked Role token attached to target creature you control.",
        ),
        (
            "Generic Hit",
            "Instant",
            "Generic Hit deals 1 damage to target creature.",
        ),
        (
            "Generic Monster",
            "Sorcery",
            "Create a Monster Role token attached to target creature you control.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        lines.push(serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012}", 970+i), "name": name, "layout": "normal", "mana_cost":"{0}", "type_line": types, "oracle_text": text, "power": "4", "toughness": "5", "keywords": if text == "Flying" { vec!["Flying"] } else { Vec::<&str>::new() }}).to_string());
    }
    let pack = CardPack::from_json_lines(&lines.join("\n")).expect("generic Oracle sources");
    let cards = pack
        .catalog()
        .cards
        .iter()
        .map(|card| card.id)
        .collect::<Vec<_>>();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"role-rule-tests!"),
        [71; 32],
        pack,
        [(PlayerId(1), cards.clone()), (PlayerId(2), cards.clone())],
        cards.len(),
    )
    .unwrap();
    let subject = hand(&engine, PlayerId(1), 970);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            subject,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )])
        .unwrap();
    let subject = batch.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(batch));
    (engine, subject)
}

fn hand(engine: &MagicEngine, player: PlayerId, id: usize) -> ObjectId {
    let definition = engine
        .pack
        .id_for_oracle(&format!("00000000-0000-4000-8000-{id:012}"))
        .unwrap();
    *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap()
}

fn apply(engine: &mut MagicEngine, kind: MagicEventKind) {
    let event = CommittedEvent {
        sequence: engine.state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind,
    };
    crate::state::apply_committed_batch(&mut engine.state, &[event]).unwrap();
}

fn create(
    engine: &mut MagicEngine,
    subject: ObjectId,
    role: &str,
    controller: PlayerId,
) -> ObjectId {
    let token = engine
        .pack
        .catalog()
        .tokens
        .iter()
        .find(|token| engine.pack.catalog().registries.card_names.id_for(role) == Some(token.name))
        .unwrap()
        .id;
    let events = super::super::token_creation::plan_effect(
        engine,
        &ObjectReference::Live(subject),
        &ProgramEffect::TokenCreationAttached {
            definition: token,
            controller,
            target: TargetRef::Object(subject),
        },
        &[],
    )
    .unwrap();
    let MagicEventKind::ObjectCreated { object, .. } = &events[0] else {
        panic!("created token");
    };
    let id = object.id;
    for event in events {
        apply(engine, event);
    }
    id
}

pub(crate) fn roles_replace_only_same_controller_and_retain_death_trigger_lki() {
    let (mut engine, subject) = fixture();
    let wicked = create(&mut engine, subject, "Wicked", PlayerId(1));
    let other = create(&mut engine, subject, "Cursed", PlayerId(2));
    assert!(
        state_based_requests(&engine.state, engine.query_environment(), true)
            .unwrap()
            .is_empty()
    );
    let royal = create(&mut engine, subject, "Royal", PlayerId(1));
    let requests = state_based_requests(&engine.state, engine.query_environment(), true).unwrap();
    assert_eq!(requests.len(), 1);
    let batch = engine.zone_batch(&requests).unwrap();
    assert_eq!(batch.transitions[0].old_object, wicked);
    let lki = batch.transitions[0].last_known.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(batch.clone()));
    let mut triggers = Vec::new();
    super::super::triggers::collect_zone_triggers(
        &engine.state,
        engine.query_environment(),
        &batch,
        engine.state.next_event,
        None,
        &mut triggers,
        &mut super::super::triggers::DepartureLimits::default(),
    )
    .unwrap();
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].source, ObjectReference::LastKnown(lki));
    assert_eq!(triggers[0].controller, PlayerId(1));
    assert!(engine.state.objects().get(other).is_some());
    assert!(engine.state.objects().get(royal).is_some());
    assert!(
        state_based_requests(&engine.state, engine.query_environment(), true)
            .unwrap()
            .is_empty()
    );
}

pub(crate) fn cursed_base_shares_timestamp_order_and_preserves_modifiers_and_keywords() {
    let (mut engine, subject) = fixture();
    let source = ObjectReference::Live(subject);
    let effect = engine.rules_query().base_power_toughness_effect(
        engine.state.effects().next_ids(1).unwrap()[0],
        &source,
        PlayerId(1),
        super::super::query::CORE_SPELL_PROGRAM,
        subject,
        (5, Some(6)),
    );
    apply(&mut engine, effect);
    create(&mut engine, subject, "Cursed", PlayerId(1));
    change_power_toughness(&mut engine, subject, 2, 3);
    let current = engine.current_characteristics(subject).unwrap();
    assert_eq!(
        (current.power, current.toughness),
        (Some(CheckedI64::new(3)), Some(CheckedI64::new(4)))
    );
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(current.keywords.contains(&flying));
    let effect = engine.rules_query().base_power_toughness_effect(
        engine.state.effects().next_ids(1).unwrap()[0],
        &source,
        PlayerId(1),
        super::super::query::CORE_SPELL_PROGRAM,
        subject,
        (7, Some(8)),
    );
    apply(&mut engine, effect);
    let current = engine.current_characteristics(subject).unwrap();
    assert_eq!(
        (current.power, current.toughness),
        (Some(CheckedI64::new(9)), Some(CheckedI64::new(11)))
    );
}

pub(crate) fn royal_granted_ward_observes_only_opponent_targeting() {
    for player in [PlayerId(1), PlayerId(2)] {
        let (mut engine, subject) = fixture();
        create(&mut engine, subject, "Royal", PlayerId(1));
        let mut driver = Driver::new();
        if player == PlayerId(2) {
            driver.commit(
                &mut engine,
                PlayerId(1),
                super::super::MagicCommand::PassPriority,
            );
        }
        let hit = hand(&engine, player, 974);
        driver.cast_target(
            &mut engine,
            player,
            hit,
            super::super::Target::Object(subject),
        );
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
        assert_eq!(stack.len(), if player == PlayerId(1) { 1 } else { 2 });
        if player == PlayerId(2) {
            assert!(stack.iter().any(|object| matches!(&engine.state.objects().get(*object).unwrap().role, ObjectRole::StackAbility(ability) if ability.source == ObjectReference::Live(subject) && ability.controller == PlayerId(1))));
        }
    }
}

#[test]
fn role_attachment_does_not_follow_a_reentered_creature() {
    monster_tests::monster_modifies_only_its_host_and_replacement_removes_trample();
    monster_tests::attached_token_batch_reserves_both_object_and_relation_ids();
    young_hero_tests::young_hero_triggers_at_three_but_not_four_and_rechecks_at_resolution();
    young_hero_player_view_tests::young_hero_views_bind_reflexive_payment_and_target_then_rebuild_role();
    batch_tests::assert_token_proposals_reserve_distinct_objects_within_one_resolution();
    let (mut engine, subject) = fixture();
    let role = create(&mut engine, subject, "Cursed", PlayerId(1));
    assert_eq!(
        engine
            .current_characteristics(subject)
            .unwrap()
            .power
            .unwrap()
            .get(),
        1
    );
    let departed = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            subject,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let hand = departed.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(departed));
    let returned = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            hand,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )])
        .unwrap();
    let successor = returned.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(returned));
    assert_ne!(subject, successor);
    assert_eq!(
        engine
            .current_characteristics(successor)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    let requests = state_based_requests(&engine.state, engine.query_environment(), true).unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        engine.zone_batch(&requests).unwrap().transitions[0].old_object,
        role
    );
    assert_ne!(create(&mut engine, successor, "Royal", PlayerId(1)), role);
    assert_eq!(
        engine
            .current_characteristics(successor)
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
}

#[test]
fn role_candidates_include_attached_nontoken_copies() {
    let _verify = crate::state::MemoVerification::enter();
    let (mut engine, subject) = fixture();
    let old_role = create(&mut engine, subject, "Wicked", PlayerId(1));
    let card = hand(&engine, PlayerId(2), 970);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )])
        .unwrap();
    let copy = batch.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(batch));
    let copiable = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        old_role,
    )
    .unwrap();
    let event = MagicEventKind::CopyStateChanged {
        object: copy,
        before: None,
        after: Some(Box::new(crate::state::CopyState {
            copiable,
            copied_from: ObjectReference::Live(old_role),
            creator: None,
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        })),
    };
    apply(&mut engine, event);
    assert!(!engine.state.active_object(copy).unwrap().is_token());
    let event = MagicEventKind::RelationCreated(crate::state::RelationState {
        id: engine.state.relations().next_ids(1).unwrap()[0],
        game: engine.state.active_game_id(),
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(copy),
        to: RelationEndpoint::Object(subject),
        source: RulesSource::Object(ObjectReference::Live(copy)),
        created_at: engine.state.next_timestamp,
        duration: crate::state::Duration::Permanent,
    });
    apply(&mut engine, event);
    let requests = state_based_requests(&engine.state, engine.query_environment(), true).unwrap();
    let batch = engine.zone_batch(&requests).unwrap();
    assert_eq!(batch.transitions.len(), 1);
    assert_eq!(batch.transitions[0].old_object, old_role);
}

#[test]
fn token_entry_time_does_not_follow_a_control_change() {
    let (mut engine, subject) = fixture();
    let old_token = create(&mut engine, subject, "Cursed", PlayerId(2));
    assert!(engine.state.objects().get(old_token).unwrap().is_token());
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), old_token),
        Some(true)
    );

    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let target = |tokens_only| vizier_content_magic::TargetPredicate::PermanentEnteredThisTurn {
        card_types: vec![creature],
        tokens_only,
    };
    assert!(super::super::query::target_matches(
        &engine,
        &target(false),
        PlayerId(1),
        &ObjectReference::Live(subject),
        None,
        &TargetRef::Object(subject),
    ));
    assert!(
        !super::super::query::target_matches(
            &engine,
            &target(true),
            PlayerId(1),
            &ObjectReference::Live(subject),
            None,
            &TargetRef::Object(subject),
        ),
        "a newly entered nontoken never matches token-only"
    );
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), old_token),
        Some(false)
    );
    let ObjectRole::Permanent(before) = engine.state.objects().get(old_token).unwrap().role.clone()
    else {
        panic!("live token");
    };
    let mut after = before.clone();
    after.base_controller = PlayerId(1);
    after.controlled_since = engine.state.next_timestamp;
    apply(
        &mut engine,
        MagicEventKind::PermanentChanged {
            object: old_token,
            before,
            after,
            tapped_by: None,
        },
    );
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), old_token),
        Some(false),
        "a stolen old token did not enter"
    );
    let new_token = create(&mut engine, subject, "Wicked", PlayerId(2));
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), new_token),
        Some(true)
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([87; 16]),
            [87; 32],
            engine.card_pack().clone(),
            &graph,
            &super::super::test_support::recipient_truth(&engine, &graph),
        )
        .expect("recipient root retains battlefield and turn timestamps");
        for (name, expected) in [("Cursed", false), ("Wicked", true)] {
            let token_name = root
                .pack
                .catalog()
                .registries
                .card_names
                .id_for(name)
                .unwrap();
            let id = root
                .state
                .objects()
                .iter()
                .find_map(|(id, object)| {
                    let crate::state::Representation::CardLike(card) = &object.representation
                    else {
                        return None;
                    };
                    let crate::state::CardSubstrate::Token { definition, .. } = &card.substrate
                    else {
                        return None;
                    };
                    (root.pack.catalog().token(*definition)?.name == token_name).then_some(id)
                })
                .expect("public token in recipient root");
            assert_eq!(
                super::super::celebration::entered_this_turn(root.rules_query(), id),
                Some(expected),
                "{name} recipient entry time"
            );
            let enchantment = root
                .pack
                .catalog()
                .registries
                .card_types
                .id_for("Enchantment")
                .unwrap();
            let predicate = vizier_content_magic::TargetPredicate::PermanentEnteredThisTurn {
                card_types: vec![enchantment],
                tokens_only: true,
            };
            assert_eq!(
                super::super::query::target_matches(
                    &root,
                    &predicate,
                    PlayerId(1),
                    &ObjectReference::Live(id),
                    None,
                    &TargetRef::Object(id),
                ),
                expected,
                "{name} entered-this-turn token target in recipient root",
            );
        }
    }

    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            subject,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let new_card = batch.transitions[0].successors[0].object.id;
    apply(&mut engine, MagicEventKind::ZoneChanged(batch));
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), subject),
        None,
        "the departed incarnation must not follow its successor"
    );
    assert_eq!(
        super::super::celebration::entered_this_turn(engine.rules_query(), new_card),
        None,
        "graveyard cards are not battlefield entries"
    );
}
