use super::*;
use crate::game::test_support::Driver;
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = include_str!("../../../../fixtures/cards/foundation-saga.jsonl");
const SOURCE: &str = "00000000-0000-4000-8000-00000000a714";
const SINGLE: &str = "00000000-0000-4000-8000-00000000a715";

fn setup(oracle: &str, lore: i64) -> (MagicEngine, Driver, ObjectId) {
    setup_sources(oracle, lore, 1)
}

fn setup_sources(oracle: &str, lore: i64, count: usize) -> (MagicEngine, Driver, ObjectId) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let definition = pack.id_for_oracle(oracle).unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: true,
                    plus_one_counters: 0,
                    attached_to: None,
                };
                count
            ],
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    for object in engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec()
    {
        engine
            .state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .counters
            .insert(LORE_COUNTER, GameInt::new(lore));
    }
    let address = engine.state.active_flow_address();
    let flow = engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap();
    flow.turn.phase = crate::state::PhaseKind::Beginning;
    flow.turn.step = Some(crate::state::StepKind::Draw);
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new(), source)
}

#[test]
fn a_completed_saga_is_sacrificed_with_its_original_lethal_damage() {
    use crate::game::{
        MINUS_ONE_MINUS_ONE_COUNTER, MagicCommandMeta, MagicOutcome, PLUS_ONE_PLUS_ONE_COUNTER,
    };
    use crate::state::{RuleTag, RulesSource};
    use vizier_core::{ActorId, ClientCommandId};

    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"8b4bfdc5-8c0a-40c3-abbf-ada4a536dc34","name":"Summon: Choco/Mog","layout":"saga","mana_cost":"{2}{W}","type_line":"Enchantment Creature — Saga Bird Moogle","oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III, IV — Stampede! — Other creatures you control get +1/+0 until end of turn.","power":"3","toughness":"3"}
{"oracle_id":"4ce6c946-7a93-4a8d-a2c9-086cbd036e3c","name":"Regenerate","layout":"normal","mana_cost":"{1}{G}","type_line":"Instant","oracle_text":"Regenerate target creature."}"#,
    )
    .unwrap();
    let subject = pack.id_for_name("Summon: Choco/Mog").unwrap();
    let regenerate = pack.id_for_name("Regenerate").unwrap();
    let program = pack.abilities(regenerate)[0].primary_program().unwrap();
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: subject,
                    owner: player,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 1,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: regenerate,
                    owner: player,
                    zone: ZoneKind::Graveyard,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .unwrap();

    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let spell_slot = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)))[0];
    // The fixture starts at the end of the final chapter's resolution. Its
    // damage, counter bag, and existing shield must reach the same SBA check.
    let object = engine.state.objects_mut().get_mut(source).unwrap();
    object.counters.insert(LORE_COUNTER, 4.into());
    object
        .counters
        .insert(MINUS_ONE_MINUS_ONE_COUNTER, 1.into());
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("creature Saga");
    };
    permanent.damage.marked = 3.into();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let effect = engine.state.effects().next_ids(1).unwrap()[0];
    let shield = crate::game::regeneration::shield_event(
        &engine,
        effect,
        &ObjectReference::Live(spell_slot),
        player,
        program,
        source,
    );
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        actor: ActorId(101),
        command_id: ClientCommandId(1),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let outcome = engine.commit_with_state_based(
        meta,
        RulesSource::Rule(RuleTag(70115)),
        vec![shield],
        player,
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("simultaneous sacrifice failed: {outcome:?}");
    };
    let transition = batch
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .find(|transition| transition.old_object == source)
        .expect("completed Saga left the battlefield");
    assert_eq!(transition.reason, ZoneMoveReason::Sacrifice);
    assert!(matches!(
        &transition.last_known.object.role,
        ObjectRole::Permanent(permanent) if permanent.damage.marked.get() == 3 && !permanent.tapped
    ));
    assert_eq!(
        transition.last_known.object.counters[&PLUS_ONE_PLUS_ONE_COUNTER].get(),
        1
    );
    assert_eq!(
        transition.last_known.object.counters[&MINUS_ONE_MINUS_ONE_COUNTER].get(),
        1
    );
    Driver::new().checkpoint(&engine);
}

pub(crate) fn final_chapter_returns_a_new_transformed_object_and_resets_counters() {
    let (mut engine, mut driver, source) = setup(SOURCE, 2);
    driver.enter_main(&mut engine);
    assert!(
        engine.state.active_object(source).is_some(),
        "the pending chapter protects its Saga"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.state.active_object(source).is_none());
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_ne!(source, returned);
    let object = engine.state.active_object(returned).unwrap();
    assert!(object.counters.is_empty());
    let ObjectRole::Permanent(permanent) = &object.role else {
        panic!("returned permanent");
    };
    assert!(!permanent.tapped);
    assert_eq!(permanent.base_controller, PlayerId(1));
    let current = engine.current_characteristics(returned).unwrap();
    assert_eq!(current.power.unwrap().get(), 2);
    assert_eq!(current.toughness.unwrap().get(), 3);
    assert_eq!(
        object.representation.card_like().unwrap().face.orientation,
        crate::state::FaceOrientation::Transformed
    );
    driver.checkpoint(&engine);
}

pub(crate) fn single_faced_saga_is_exiled_but_cannot_return_transformed() {
    let (mut engine, mut driver, source) = setup(SINGLE, 2);
    driver.enter_main(&mut engine);
    driver.resolve(&mut engine);
    assert!(engine.state.active_object(source).is_none());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
}

pub(crate) fn return_uses_the_chapter_controller_after_control_changes() {
    let (mut engine, mut driver, source) = setup(SOURCE, 2);
    driver.enter_main(&mut engine);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("Saga");
    };
    permanent.base_controller = PlayerId(2);
    driver.resolve(&mut engine);
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let current = engine.current_characteristics(returned).unwrap();
    assert_eq!(current.controller, Some(PlayerId(1)));
}

#[test]
fn concurrent_final_chapters_return_only_their_own_successors() {
    let (mut engine, mut driver, _) = setup_sources(SOURCE, 2, 2);
    let old = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    driver.enter_main(&mut engine);
    let order = engine
        .pending_trigger_order_decision()
        .expect("concurrent chapter order");
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        order.player,
        order.choose(order.candidates.clone()).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        2
    );
    driver.resolve(&mut engine);
    let midway = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(midway.iter().filter(|id| old.contains(id)).count(), 1);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let returned = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(returned.len(), 2);
    for object in returned {
        assert!(!old.contains(object));
        let state = engine.state.active_object(*object).unwrap();
        assert!(state.counters.is_empty());
        assert_eq!(
            state.representation.card_like().unwrap().face.orientation,
            crate::state::FaceOrientation::Transformed
        );
    }
    for object in old {
        assert!(
            super::super::exile_return_transformed::plan(
                engine.rules_query(),
                &crate::state::TargetRef::Object(object),
                PlayerId(1),
                false,
            )
            .unwrap()
            .is_none()
        );
    }
    driver.checkpoint(&engine);
}

pub(crate) mod entry_variants {
    use super::*;
    use crate::game::test_support::{Driver, move_to_zone};
    use crate::{CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    const ORACLE: &str = "00000000-0000-4000-8000-000000000714";
    pub(in crate::game) fn setup(text: &str, zone: ZoneKind) -> (MagicEngine, Driver, ObjectId) {
        setup_many(text, zone, 1)
    }
    pub(in crate::game) fn setup_many(
        text: &str,
        zone: ZoneKind,
        count: usize,
    ) -> (MagicEngine, Driver, ObjectId) {
        let json = serde_json::json!({
            "oracle_id": ORACLE, "name": "Generic Saga", "layout": "saga",
            "type_line": "Enchantment — Saga", "mana_cost": "{0}", "oracle_text": text, "keywords": []
        })
        .to_string();
        let pack = CardPack::from_json_lines(&json).unwrap();
        let definition = pack.id_for_oracle(ORACLE).unwrap();
        let engine = MagicEngine::new_puzzle(
            MatchId([71; 16]),
            [14; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    PuzzleCard {
                        definition,
                        owner: PlayerId(1),
                        zone,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    };
                    count
                ],
            },
        )
        .unwrap();
        let object = engine.objects_in(
            engine.location(zone, (zone != ZoneKind::Battlefield).then_some(PlayerId(1))),
        )[0];
        (engine, Driver::new(), object)
    }
    fn add_lore(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId, count: i64) {
        let before = engine
            .state
            .objects()
            .get(source)
            .unwrap()
            .counters
            .get(&LORE_COUNTER)
            .copied()
            .unwrap_or(GameInt::ZERO);
        driver.restored.clear();
        let outcome = engine.commit_with_state_based(
            driver.meta(engine, PlayerId(1)),
            crate::state::RulesSource::Rule(crate::state::RuleTag(714)),
            vec![MagicEventKind::ObjectCounterChanged {
                object: source,
                kind: LORE_COUNTER,
                before,
                after: count.into(),
                by: None,
            }],
            PlayerId(1),
        );
        assert!(
            matches!(outcome, crate::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        driver.next_command += 1;
    }

    pub(crate) fn entry_chapter_waits_for_resolution_and_final_chapter_sacrifices() {
        let (mut engine, mut driver, hand) = setup(
            "I — You gain 1 life.\nII — You gain 2 life.",
            ZoneKind::Hand,
        );
        driver.enter_main(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: hand },
        );
        driver.pass_window(&mut engine);
        let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        assert_eq!(
            engine.state.objects().get(source).unwrap().counters[&LORE_COUNTER].get(),
            1
        );
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
        add_lore(&mut engine, &mut driver, source, 2);
        assert!(engine.state.objects().get(source).is_some());
        driver.resolve(&mut engine);
        assert!(engine.state.objects().get(source).is_none());
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 23);
    }

    pub(crate) fn crossed_chapters_are_queued_and_decreases_do_not_trigger() {
        crate::game::resolution_evaluation::frozen_entries_share_the_integer_declaration();
        let (mut engine, mut driver, hand) = setup(
            "I, II, III — You gain 1 life.\nIV — You gain 2 life.",
            ZoneKind::Hand,
        );
        driver.enter_main(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: hand },
        );
        driver.pass_window(&mut engine);
        let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        let mut triggers = Vec::new();
        observe(
            engine.rules_query(),
            source,
            0,
            3,
            vizier_core::EventSeq(1),
            &mut triggers,
        )
        .unwrap();
        assert_eq!(triggers.len(), 3);
        assert!(
            triggers
                .iter()
                .all(|trigger| trigger.source == ObjectReference::Live(source))
        );
        triggers.clear();
        observe(
            engine.rules_query(),
            source,
            3,
            1,
            vizier_core::EventSeq(1),
            &mut triggers,
        )
        .unwrap();
        assert!(triggers.is_empty());
        // A pending chapter keeps its captured old incarnation after departure.
        move_to_zone(
            &mut engine,
            source,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            driver.next_command,
        );
        driver.next_command += 1;
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
    }
}
