use super::*;
use crate::game::test_support::{CARDS, FOREST, move_to_zone, setup_battlefield};
use crate::state::ObjectRole;

#[path = "resolution_staged_spell_scope_tests.rs"]
mod scope;

const TRANSMUTE: &str = "00000000-0000-4000-8000-000000000941";
const FODDER: &str = "00000000-0000-4000-8000-000000000942";
const LOW_ARTIFACT: &str = "00000000-0000-4000-8000-000000000943";
const HIGH_ARTIFACT: &str = "00000000-0000-4000-8000-000000000944";
const NONARTIFACT: &str = "00000000-0000-4000-8000-000000000945";
const LAND_TAX: &str = "00000000-0000-4000-8000-000000000301";
const LAND_TAX_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000301","name":"Land Tax","layout":"normal","mana_cost":"{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, if an opponent controls more lands than you, you may search your library for up to three basic land cards, reveal them, put them into your hand, then shuffle.","colors":["W"],"keywords":[],"produced_mana":null}"#;

const STAGED_SEARCH_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000941","name":"Generic Transmutation","layout":"normal","mana_cost":"{U}{U}","type_line":"Sorcery","oracle_text":"Sacrifice an artifact. If you do, search your library for an artifact card. If that card's mana value is less than or equal to the sacrificed artifact's mana value, put it onto the battlefield. If it's greater, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle."}
{"oracle_id":"00000000-0000-4000-8000-000000000942","name":"Generic Four-Mana Relic","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000943","name":"Generic Two-Mana Relic","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000944","name":"Generic Six-Mana Relic","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000945","name":"Generic Library Creature","layout":"normal","mana_cost":"{1}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#;

fn setup(match_id: MatchId) -> (MagicEngine, Driver) {
    setup_in_context(match_id, false)
}

fn setup_in_context(match_id: MatchId, child: bool) -> (MagicEngine, Driver) {
    let first = [LOW_ARTIFACT, HIGH_ARTIFACT, NONARTIFACT, TRANSMUTE, FODDER];
    let second = [
        LOW_ARTIFACT,
        HIGH_ARTIFACT,
        NONARTIFACT,
        LOW_ARTIFACT,
        FODDER,
    ];
    let mut engine =
        engine_with_card_source_and_opening(match_id, STAGED_SEARCH_CARDS, &first, &second, 2);
    if child {
        let retained = object_in(&engine, Some(PlayerId(2)), ZoneKind::Library, HIGH_ARTIFACT);
        let mut cards = Vec::new();
        for player in [PlayerId(1), PlayerId(2)] {
            for zone in [ZoneKind::Hand, ZoneKind::Library] {
                cards.extend(
                    engine
                        .objects_in(engine.location(zone, Some(player)))
                        .iter()
                        .filter(|object| **object != retained)
                        .map(|object| (*object, zone)),
                );
            }
        }
        crate::game::tests::instance_isolation::select_child(&mut engine);
        for (object, zone) in cards {
            crate::game::tests::instance_isolation::move_card(&mut engine, object, zone);
        }
    }
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .expect("selected game")
        .players
        .get_mut(&PlayerId(1))
        .expect("first player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut driver = Driver::new();
    let fodder = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FODDER);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: fodder },
    );
    driver.pass_window(&mut engine);
    assert!(has_definition(&engine, None, ZoneKind::Battlefield, FODDER));
    (engine, driver)
}

fn begin_search(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> super::super::PendingObjectChoiceDecision {
    let sacrifice = begin_sacrifice(engine, driver);
    let fodder = object_in(engine, None, ZoneKind::Battlefield, FODDER);
    assert_eq!(sacrifice.candidates, [fodder]);
    resume_committed(
        engine,
        driver,
        sacrifice.choose(fodder).expect("sacrifice fodder"),
    );
    assert!(has_definition(
        engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        FODDER
    ));
    engine
        .pending_object_choice_decision()
        .expect("library object choice")
}

fn begin_sacrifice(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> super::super::PendingObjectChoiceDecision {
    let transmute = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, TRANSMUTE);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: transmute },
    );
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("first resolution priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second resolution priority")
    };
    let outcome = driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "begin staged search resolution".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(sacrifice) = outcome else {
        panic!("sacrifice choice: {outcome:?}")
    };
    sacrifice
}

fn resume_committed(engine: &mut MagicEngine, driver: &Driver, command: MagicCommand) {
    let meta = driver.meta(engine, PlayerId(1));
    let in_flight = engine.in_flight.as_ref().expect("pending staged decision");
    assert!(
        in_flight.matches_resume_meta(meta),
        "{in_flight:?} {meta:?}"
    );
    assert_eq!(in_flight.decision_player, PlayerId(1));
    assert!(in_flight.validate_fence_in(engine).is_ok());
    let transaction_actor = in_flight.meta.actor;
    let transaction_command = in_flight.meta.command_id;
    if let super::super::in_flight::InFlightStage::ObjectChoice { candidates, chosen } =
        &in_flight.stage
    {
        assert!(engine.validate_object_choice_in_flight(in_flight, candidates, chosen));
    }
    let outcome = engine.submit(meta, command);
    let MagicOutcome::Committed(batch) = &outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(batch.actor, transaction_actor);
    assert_eq!(batch.command, transaction_command);
    assert_eq!(
        engine
            .idempotency
            .get(&(transaction_actor, transaction_command))
            .map(|stored| &stored.outcome),
        Some(&outcome)
    );
    if let Some(next) = engine.in_flight.as_ref() {
        assert_eq!(batch.command, next.meta.command_id);
        assert_eq!(batch.actor, next.meta.actor);
        assert_eq!(batch.revision, next.meta.base_revision);
        assert_eq!(
            engine
                .idempotency
                .get(&(next.meta.actor, next.meta.command_id))
                .map(|stored| &stored.outcome),
            Some(&outcome)
        );
        assert!(engine.validate_in_flight().is_ok());
    }
}

fn selected_candidate(
    engine: &MagicEngine,
    choice: &super::super::PendingObjectChoiceDecision,
    oracle: &str,
) -> ObjectId {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    choice
        .candidates
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("candidate")
}

fn has_definition(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> bool {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .any(|object| engine.card_definition(*object) == Some(definition))
}

#[test]
fn lower_mana_value_search_result_enters_without_payment() {
    let (mut engine, mut driver) = setup(MatchId(*b"stage-low-test01"));
    let search = begin_search(&mut engine, &mut driver);
    assert_eq!(search.candidates.len(), 2);
    let view = engine.project(PlayerId(1));
    let library = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .unwrap();
    assert_eq!(library.cards.len(), search.candidates.len());
    assert!(
        library
            .cards
            .iter()
            .all(|card| card.definition != engine.pack.id_for_oracle(NONARTIFACT).unwrap())
    );
    assert!(
        engine
            .project(PlayerId(2))
            .zones
            .iter()
            .filter(|zone| zone.kind == ZoneKind::Library)
            .all(|zone| zone.cards.is_empty())
    );

    assert!(search
        .candidates
        .iter()
        .all(|object| engine.card_definition(*object)
            != engine.pack.id_for_oracle(NONARTIFACT)));
    let illegal = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, NONARTIFACT);
    assert_eq!(
        engine.submit(
            driver.meta(&engine, PlayerId(1)),
            MagicCommand::ChooseObject {
                decision_id: search.id,
                decision_revision: search.expected_revision,
                object: illegal,
            },
        ),
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    );
    let selected = selected_candidate(&engine, &search, LOW_ARTIFACT);

    resume_committed(
        &mut engine,
        &driver,
        search.choose(selected).expect("choose lower-mana artifact"),
    );

    assert!(engine.pending_payment().is_none());
    assert!(engine.stack_objects().is_empty());
    assert!(has_definition(
        &engine,
        None,
        ZoneKind::Battlefield,
        LOW_ARTIFACT
    ));
    assert!(has_definition(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        TRANSMUTE
    ));
}

#[test]
fn greater_mana_value_search_result_stays_private_until_paid() {
    let (mut engine, mut driver) = setup(MatchId(*b"stage-paid-test1"));
    let search = begin_search(&mut engine, &mut driver);
    let selected = selected_candidate(&engine, &search, HIGH_ARTIFACT);

    resume_committed(
        &mut engine,
        &driver,
        search
            .choose(selected)
            .expect("choose greater-mana artifact"),
    );

    assert_eq!(
        super::super::resolution_staged_spell::requirements(&engine, engine.stack_objects()[0]),
        Some((
            PlayerId(1),
            vec![crate::state::ManaRequirement::Generic(CheckedI64::new(2))]
        ))
    );
    let high_definition = engine
        .pack
        .id_for_oracle(HIGH_ARTIFACT)
        .expect("high artifact");
    let knows_selected = |viewer| {
        engine.project(viewer).zones.iter().any(|zone| {
            zone.kind == ZoneKind::Library
                && zone.owner == Some(PlayerId(1))
                && zone
                    .cards
                    .iter()
                    .any(|card| card.definition == high_definition)
        })
    };
    assert!(knows_selected(PlayerId(1)));
    assert!(!knows_selected(PlayerId(2)));
    assert!(engine.project(PlayerId(1)).payment.is_some());
    assert!(engine.project(PlayerId(2)).payment.is_none());
    let payment = engine.pending_payment().expect("difference payment");
    assert!(payment.cancelable);
    resume_committed(
        &mut engine,
        &driver,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );

    let resolution = engine.batches().last().expect("payment resolution batch");
    let mana_paid = resolution
        .events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::ManaChanged { .. }))
        .expect("dynamic payment event");
    let result_moved = resolution
        .events
        .iter()
        .position(|event| {
            matches!(&event.kind, MagicEventKind::ZoneChanged(batch)
                if batch.transitions.iter().any(|transition| transition.old_object == selected))
        })
        .expect("selected artifact move");
    let library_shuffled = resolution
        .events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        .expect("library shuffle");
    assert!(mana_paid < result_moved && result_moved < library_shuffled);

    assert!(has_definition(
        &engine,
        None,
        ZoneKind::Battlefield,
        HIGH_ARTIFACT
    ));
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn greater_mana_value_search_result_moves_to_owner_graveyard_when_declined() {
    let (mut engine, mut driver) = setup(MatchId(*b"stage-decl-test1"));
    let search = begin_search(&mut engine, &mut driver);
    let selected = selected_candidate(&engine, &search, HIGH_ARTIFACT);
    resume_committed(
        &mut engine,
        &driver,
        search
            .choose(selected)
            .expect("choose greater-mana artifact"),
    );
    let payment = engine.pending_payment().expect("difference payment");
    resume_committed(
        &mut engine,
        &driver,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );

    assert!(has_definition(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        HIGH_ARTIFACT
    ));
    assert!(!has_definition(
        &engine,
        None,
        ZoneKind::Battlefield,
        HIGH_ARTIFACT
    ));
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn optional_search_may_find_nothing_and_still_shuffles() {
    let (mut engine, mut driver) = setup(MatchId(*b"stage-none-test1"));
    let search = begin_search(&mut engine, &mut driver);
    resume_committed(&mut engine, &driver, search.cancel());

    assert!(engine.pending_payment().is_none());
    assert!(engine.stack_objects().is_empty());
    assert!(has_definition(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Library,
        LOW_ARTIFACT
    ));
    assert!(has_definition(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Library,
        HIGH_ARTIFACT
    ));
    assert!(
        engine
            .batches()
            .last()
            .expect("resolution batch")
            .events
            .iter()
            .any(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
    );
    triggered_basic_land_search_continues_until_its_limit();
}

fn triggered_basic_land_search_continues_until_its_limit() {
    let cards = format!("{CARDS}\n{LAND_TAX_CARD}");
    let (mut engine, _, mut driver, _, _) = setup_battlefield(
        MatchId(*b"land-tax-three!!"),
        &cards,
        &[LAND_TAX, FOREST],
        &[FOREST, FOREST],
    );
    let forest = engine
        .pack
        .id_for_oracle(FOREST)
        .expect("Forest definition");
    let forests = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.controller(*object) == Some(PlayerId(1))
                && engine.card_definition(*object) == Some(forest)
        })
        .collect::<Vec<_>>();
    assert_eq!(forests.len(), 3);
    for (sequence, forest) in [1, 2].into_iter().zip(forests.into_iter().take(2)) {
        move_to_zone(
            &mut engine,
            forest,
            ZoneKind::Library,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            sequence,
        );
    }

    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::PassPriority,
        "resolve Land Tax trigger".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(optional) = outcome else {
        panic!("Land Tax search offer: {outcome:?}");
    };
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        optional.choose(optional.source).expect("accept the search"),
        "accept Land Tax search".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(first) = outcome else {
        panic!("first Land Tax choice: {outcome:?}")
    };
    assert_eq!(first.candidates.len(), 3);
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("library-search recipient graph");
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("library choice");
    assert_eq!((choice.candidates.len(), choice.chosen.len()), (3, 0));
    assert_eq!(choice.inspected.len(), 3);
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent library-search graph");
    assert!(opponent.pending && opponent.pending_object_choice.is_none());
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        first.choose(first.candidates[0]).expect("first basic land"),
        "choose first basic land".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(second) = outcome else {
        panic!("second Land Tax choice: {outcome:?}")
    };
    assert_eq!(second.candidates.len(), 2);
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("partially selected library-search graph");
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("library choice");
    assert_eq!((choice.candidates.len(), choice.chosen.len()), (2, 1));
    assert_eq!(choice.inspected.len(), 3);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        second
            .choose(second.candidates[0])
            .expect("second basic land"),
        "choose second basic land".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(third) = outcome else {
        panic!("third Land Tax choice: {outcome:?}")
    };
    assert_eq!(third.candidates.len(), 1);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        third.choose(third.candidates[0]).expect("third basic land"),
        "choose third basic land".to_owned(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
