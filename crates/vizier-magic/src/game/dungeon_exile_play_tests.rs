//! The typed room authorizes its immediate exile arrivals and pays normal costs.
use super::venture_proofs::dungeon_room_effect_tests::{DEVICE, enter};
use crate::game::test_support;
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use crate::{CardPack, MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

#[path = "dungeon_exile_play_wire_tests.rs"]
mod wire;

const SPELL: &str = "00000000-0000-4000-8000-00000000d026";
const CHOICE_LAND: &str = "00000000-0000-4000-8000-00000000d028";
const SPELL_LAND: &str = "00000000-0000-4000-8000-00000000d029";
const TWO_LANDS: &str = "00000000-0000-4000-8000-00000000d030";
const SPLIT: &str = "00000000-0000-4000-8000-00000000d031";
const ADVENTURE: &str = "00000000-0000-4000-8000-00000000d032";
const TWO_SPELLS: &str = "00000000-0000-4000-8000-00000000d033";
const VARIABLE_SPELL: &str = "00000000-0000-4000-8000-00000000d034";
const MODAL_SPELL: &str = "00000000-0000-4000-8000-00000000d035";
const BEHOLD_SPELL: &str = "00000000-0000-4000-8000-00000000d036";
const DRAGON: &str = "00000000-0000-4000-8000-00000000d037";

fn pack() -> CardPack {
    let compiled = compile_pack();
    CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash)
        .unwrap()
}

fn compile_pack() -> vizier_content_magic_compiler::CompiledCatalog {
    let dungeon = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000d027",
        "name": "Generic Exile Play Dungeon", "layout": "normal", "type_line": "Dungeon",
        "oracle_text": "Entry — Exile the top two cards of your library. You may play them. (Leads to: Bottom)\nBottom — You gain 1 life.",
    });
    let device = serde_json::json!({
        "oracle_id": DEVICE, "name": "Generic Venture Device", "layout": "normal",
        "type_line": "Artifact", "oracle_text": "{0}: Venture into the dungeon.",
    });
    let spell = serde_json::json!({
        "oracle_id": SPELL, "name": "Generic Green Spell", "layout": "normal",
        "type_line": "Sorcery", "mana_cost": "{G}", "oracle_text": "You gain 1 life.",
    });
    let land = serde_json::json!({
        "oracle_id": CHOICE_LAND, "name": "Generic Color Land", "layout": "normal",
        "type_line": "Land",
        "oracle_text": "As this land enters, choose a color.\n{T}: Add one mana of the chosen color.",
    });
    let spell_land = serde_json::json!({
        "oracle_id": SPELL_LAND, "name": "Generic Green Rite // Generic Blue Gate",
        "layout": "modal_dfc",
        "card_faces": [
            {"name": "Generic Green Rite", "type_line": "Sorcery", "mana_cost": "{G}",
             "oracle_text": "You gain 1 life."},
            {"name": "Generic Blue Gate", "type_line": "Land",
             "oracle_text": "This land enters tapped.\nThis land enters with a charge counter on it.\n{T}: Add {U}."}
        ],
    });
    let two_lands = serde_json::json!({
        "oracle_id": TWO_LANDS, "name": "Generic White Gate // Generic Color Gate",
        "layout": "modal_dfc",
        "card_faces": [
            {"name": "Generic White Gate", "type_line": "Land", "oracle_text": "{T}: Add {W}."},
            {"name": "Generic Color Gate", "type_line": "Land",
             "oracle_text": "As this land enters, choose a color.\n{T}: Add one mana of the chosen color."}
        ],
    });
    let split = serde_json::json!({
        "oracle_id": SPLIT, "name": "Generic Start // Generic Finish",
        "layout": "split",
        "card_faces": [
            {"name": "Generic Start", "type_line": "Instant", "mana_cost": "{G}",
             "oracle_text": "You gain 1 life.\nFuse"},
            {"name": "Generic Finish", "type_line": "Sorcery", "mana_cost": "{G}",
             "oracle_text": "You gain 3 life.\nFuse"}
        ],
    });
    let adventure = serde_json::json!({
        "oracle_id": ADVENTURE, "name": "Generic Scholar // Generic Study",
        "layout": "adventure",
        "card_faces": [
            {"name": "Generic Scholar", "type_line": "Creature — Human Wizard", "mana_cost": "{G}",
             "power": "2", "toughness": "2", "oracle_text": ""},
            {"name": "Generic Study", "type_line": "Sorcery — Adventure", "mana_cost": "{G}",
             "oracle_text": "You gain 2 life."}
        ],
    });
    let two_spells = serde_json::json!({
        "oracle_id": TWO_SPELLS, "name": "Generic Green Blessing // Generic Healing Spell",
        "layout": "modal_dfc",
        "card_faces": [
            {"name": "Generic Green Blessing", "type_line": "Sorcery", "mana_cost": "{G}",
             "oracle_text": "You gain 1 life."},
            {"name": "Generic Healing Spell", "type_line": "Instant", "mana_cost": "{G}",
             "oracle_text": "You gain 4 life."}
        ],
    });
    let variable_spell = serde_json::json!({
        "oracle_id": VARIABLE_SPELL, "name": "Generic Variable Spell", "layout": "normal",
        "type_line": "Sorcery", "mana_cost": "{X}",
        "oracle_text": "Generic Variable Spell deals X damage to any target.",
    });
    let modal_spell = serde_json::json!({
        "oracle_id": MODAL_SPELL, "name": "Generic Choice Spell", "layout": "normal",
        "type_line": "Sorcery", "mana_cost": "{G}",
        "oracle_text": "Choose one —\n• You gain 2 life.\n• You gain 3 life.",
    });
    let behold_spell = serde_json::json!({
        "oracle_id": BEHOLD_SPELL, "name": "Generic Watcher", "layout": "normal",
        "type_line": "Creature — Human", "mana_cost": "{0}", "power": "1", "toughness": "1",
        "oracle_text": "As an additional cost to cast this spell, behold a Dragon or pay {2}.",
    });
    let dragon = serde_json::json!({
        "oracle_id": DRAGON, "name": "Generic Dragon", "layout": "normal",
        "type_line": "Creature — Dragon", "mana_cost": "{4}", "power": "3", "toughness": "3",
    });
    let ruleset = vizier_content_magic_compiler::default_ruleset().unwrap();
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let cards = format!(
        "{}\n{dungeon}\n{device}\n{spell}\n{land}\n{spell_land}\n{two_lands}\n{split}\n{adventure}\n{two_spells}\n{variable_spell}\n{modal_spell}\n{behold_spell}\n{dragon}",
        test_support::CARDS
    )
    .lines()
    .filter(|line| !line.is_empty())
    .map(|line| grammar.compile_json_line(line, &ruleset).unwrap())
    .collect();
    vizier_content_magic_compiler::compile_catalog(
        &ruleset,
        cards,
        None,
        vizier_content_magic_compiler::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}

fn assert_roots(engine: &crate::MagicEngine, unrelated: vizier_core::ObjectId, stage: &str) {
    use crate::recipient::{ObservationCursor, Position, StreamScope};
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.pack.ruleset().hash(),
                content: engine.pack.canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap_or_else(|error| panic!("exile play view at {stage} for {viewer:?}: {error:?}"));
        let graph = view.recipient().graph();
        let source = graph
            .draw_cast_source
            .as_ref()
            .expect("public exile receipt");
        let exiled = projection.handle(unrelated);
        assert!(!source.drawn.contains(&crate::AnalysisHandle(exiled)));
        let truth = test_support::recipient_audit_truth(engine, &projection, &view);
        let root = crate::MagicEngine::from_semantic_graph(
            MatchId([82; 16]),
            [83; 32],
            engine.pack.clone(),
            graph,
            &truth,
        );
        if graph.is_private_wait_for(viewer) {
            assert_eq!(viewer, PlayerId(2));
            assert!(matches!(
                root,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
            assert!(view.view().mode.is_none() && view.view().payment.is_none());
            continue;
        }
        let mut root = root
            .unwrap_or_else(|error| panic!("exile play root at {stage} for {viewer:?}: {error:?}"));
        if let Some(pending) = &graph.pending_object_choice {
            assert_eq!(
                root.pending_object_choice_decision()
                    .unwrap()
                    .candidates
                    .len(),
                pending.candidates.len(),
            );
        } else if let Some(variables) = &graph.pending_variables {
            let choice = root
                .pending_variable_decision()
                .expect("restored cast variables");
            assert_eq!(choice.variables, variables.variables);
            let meta = crate::MagicCommandMeta {
                player: choice.player,
                ..root.in_flight.as_ref().unwrap().meta
            };
            let outcome = root.submit(meta, choice.choose_x(1.into()).unwrap());
            assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
        } else if graph.pending_payment.is_some() {
            let payment = root.pending_payment().expect("restored cast payment");
            let command = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            };
            let meta = crate::MagicCommandMeta {
                player: payment.player,
                ..root.in_flight.as_ref().unwrap().meta
            };
            let outcome = root.submit(meta, command);
            assert!(outcome.accepted_payment_boundary(), "{outcome:?}");
        } else if let Some(modes) = &graph.pending_modes {
            let choice = root.pending_mode_decision().expect("restored face choice");
            assert_eq!(choice.modes, modes.modes);
            let meta = crate::MagicCommandMeta {
                player: choice.player,
                ..root.in_flight.as_ref().unwrap().meta
            };
            let command = choice.choose_modes(vec![choice.modes[0]]).unwrap();
            let outcome = root.submit(meta, command);
            assert!(outcome.accepted_payment_boundary(), "{outcome:?}");
            let mut forged = graph.clone();
            let choice = forged.pending_modes.as_mut().unwrap();
            choice.modes.remove(1);
            assert!(
                crate::MagicEngine::from_semantic_graph(
                    MatchId([82; 16]),
                    [83; 32],
                    engine.pack.clone(),
                    &forged,
                    &truth,
                )
                .is_err()
            );
        } else if graph.pending_entry_values.is_some() {
            let choice = root.pending_mode_decision().expect("restored entry choice");
            let meta = crate::MagicCommandMeta {
                player: choice.player,
                ..root.in_flight.as_ref().unwrap().meta
            };
            let command = choice.choose_modes(vec![crate::state::ModeId(2)]).unwrap();
            let outcome = root.submit(meta, command);
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        let mut forged = graph.clone();
        forged.draw_cast_source.as_mut().unwrap().drawn[0] = crate::AnalysisHandle(exiled);
        assert!(
            crate::MagicEngine::from_semantic_graph(
                MatchId([82; 16]),
                [83; 32],
                engine.pack.clone(),
                &forged,
                &truth,
            )
            .is_err()
        );
    }
}

fn checkpoint(engine: &crate::MagicEngine, driver: &mut test_support::Driver, stage: &str) {
    engine
        .validate_in_flight()
        .unwrap_or_else(|error| panic!("exile play checkpoint at {stage}: {error:?}"));
    driver.checkpoint(engine);
}

#[test]
fn exile_play_room_uses_the_lands_mana_before_the_parent_finishes() {
    play_room(false);
}

#[test]
fn exile_play_room_rebuilds_the_offers_and_cast_payment() {
    play_room(true);
}

#[test]
fn exile_play_room_checks_the_land_limit_after_each_play() {
    let (mut engine, mut driver, _, offer) =
        enter_room([test_support::FOREST, test_support::FOREST]);
    assert_eq!(offer.candidates.len(), 2);
    driver.commit(
        &mut engine,
        offer.player,
        offer.choose(offer.candidates[0]).unwrap(),
    );
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert!(engine.pending_object_choice_decision().is_none());
    assert_eq!(
        engine
            .player(offer.player)
            .unwrap()
            .turn_usage
            .lands_played
            .get(),
        1
    );
    let exile = engine.location(ZoneKind::Exile, None);
    assert!(engine.objects_in(exile).contains(&offer.candidates[1]));
}

#[test]
fn exile_play_room_allows_declining_the_offer() {
    let (mut engine, mut driver, unrelated, offer) = enter_room([SPELL, test_support::FOREST]);
    driver.commit(&mut engine, offer.player, offer.cancel());
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert!(engine.pending_object_choice_decision().is_none());
    let exile = engine.location(ZoneKind::Exile, None);
    assert!(engine.objects_in(exile).contains(&unrelated));
    assert_eq!(engine.objects_in(exile).len(), 3);
}

#[test]
fn exile_play_room_exiles_a_short_library_and_closes_the_offer() {
    let player = PlayerId(1);
    let (mut engine, _, mut driver, objects, _) =
        test_support::setup_battlefield_with_pack(MatchId([69; 16]), pack(), &[DEVICE], &[]);
    let library = engine.location(ZoneKind::Library, Some(player));
    assert_eq!(engine.objects_in(library).len(), 1);
    enter(&mut engine, &mut driver, objects[0]);
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(offer) = driver.pass_holder(&mut engine) else {
        panic!("the only card in the library can be played");
    };
    let [forest] = offer.candidates.as_slice() else {
        panic!("expected the only exiled card");
    };
    let exile = engine.location(ZoneKind::Exile, None);
    assert_eq!(engine.objects_in(exile), [*forest]);
    assert!(engine.objects_in(library).is_empty());
    driver.commit(&mut engine, offer.player, offer.cancel());
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert!(engine.pending_object_choice_decision().is_none());
    for player in [PlayerId(1), PlayerId(2)] {
        assert!(!crate::game::exile_play_permission::allows(
            &engine, player, *forest
        ));
    }
    driver.checkpoint(&engine);
}

#[test]
fn exile_play_room_does_not_offer_lands_on_an_opponents_turn() {
    let (engine, _, _, outcome) = resolve_room(
        [test_support::FOREST, test_support::FOREST],
        PlayerId(2),
        false,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert!(engine.pending_object_choice_decision().is_none());
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .turn_usage
            .lands_played
            .get(),
        0
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        3
    );
}

#[test]
fn exile_play_room_keeps_only_the_committed_exile_arrival() {
    let (engine, _, unrelated) =
        prepare_room([test_support::FOREST, CHOICE_LAND], PlayerId(1), false);
    crate::game::resolution_evaluation::exile_play::assert_redirected_arrival(&engine, unrelated);
}

#[test]
fn exile_play_room_preserves_land_entry_choices_and_the_land_limit() {
    let (mut engine, mut driver, unrelated, offer) =
        enter_room([CHOICE_LAND, test_support::FOREST]);
    let player = offer.player;
    let parent = engine.active_flow().stack.live_resolving();
    let definition = engine.pack.id_for_oracle(CHOICE_LAND);
    let land = offer
        .candidates
        .iter()
        .copied()
        .find(|&object| engine.card_definition(object) == definition)
        .expect("land with an as-entry choice");
    let outcome = driver.submit(
        &mut engine,
        player,
        offer.choose(land).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        panic!("issued land entry choice: {outcome:?}");
    };
    assert_eq!(engine.active_flow().stack.live_resolving(), parent);
    assert_eq!(
        engine.player(player).unwrap().turn_usage.lands_played.get(),
        0
    );
    assert_roots(&engine, unrelated, "land entry choice");
    checkpoint(&engine, &mut driver, "land entry choice");
    driver.commit(
        &mut engine,
        player,
        choice.choose_modes(vec![crate::state::ModeId(2)]).unwrap(),
    );
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert_eq!(
        engine.player(player).unwrap().turn_usage.lands_played.get(),
        1
    );
    let entered = test_support::object_in(&engine, None, ZoneKind::Battlefield, CHOICE_LAND);
    assert!(
        engine
            .state
            .active_object(entered)
            .unwrap()
            .designations
            .iter()
            .any(|choice| {
                choice.kind == crate::state::CHOSEN_COLOR_DESIGNATION
                    && choice.value == crate::state::TypedValue::Color(crate::state::Color::Blue)
            })
    );
}

#[test]
fn exile_play_room_uses_the_back_land_when_the_spell_cannot_be_paid() {
    let (mut engine, mut driver, _, offer) = enter_room([SPELL_LAND, test_support::FOREST]);
    let card = candidate(&engine, &offer, SPELL_LAND);
    let definition = engine.card_definition(card).unwrap();
    let back = engine.pack.modal_back_face(definition).unwrap();
    driver.commit(&mut engine, offer.player, offer.choose(card).unwrap());
    let permanent = test_support::object_in(&engine, None, ZoneKind::Battlefield, SPELL_LAND);
    let state = engine.state.active_object(permanent).unwrap();
    assert_eq!(state.representation.card_like().unwrap().face.face, back);
    assert!(matches!(&state.role, ObjectRole::Permanent(value) if value.tapped));
    assert_eq!(
        state
            .counters
            .values()
            .map(|value| value.get())
            .collect::<Vec<_>>(),
        [1],
    );
}

#[test]
fn exile_play_room_rebuilds_both_land_faces_and_the_back_entry_choice() {
    let (mut engine, mut driver, unrelated, offer) = enter_room([TWO_LANDS, test_support::FOREST]);
    let card = candidate(&engine, &offer, TWO_LANDS);
    let back = engine
        .pack
        .modal_back_face(engine.card_definition(card).unwrap())
        .unwrap();
    let faces = choose_faces(&mut engine, &mut driver, &offer, card);
    assert_roots(&engine, unrelated, "modal land faces");
    checkpoint(&engine, &mut driver, "modal land faces");
    let outcome = driver.submit(
        &mut engine,
        faces.player,
        faces.choose_modes(vec![faces.modes[1]]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedModes(color) = outcome else {
        panic!("issued back face entry choice: {outcome:?}");
    };
    assert_roots(&engine, unrelated, "back land entry choice");
    checkpoint(&engine, &mut driver, "back land entry choice");
    driver.commit(
        &mut engine,
        color.player,
        color.choose_modes(vec![crate::state::ModeId(2)]).unwrap(),
    );
    let permanent = test_support::object_in(&engine, None, ZoneKind::Battlefield, TWO_LANDS);
    let state = engine.state.active_object(permanent).unwrap();
    assert_eq!(state.representation.card_like().unwrap().face.face, back);
    assert!(state.designations.iter().any(|choice| {
        choice.kind == crate::state::CHOSEN_COLOR_DESIGNATION
            && choice.value == crate::state::TypedValue::Color(crate::state::Color::Blue)
    }));
}

#[test]
fn exile_play_room_casts_the_spell_face_and_reopens_the_land_offer() {
    let (mut engine, mut driver, unrelated, outcome) =
        resolve_room([SPELL_LAND, test_support::FOREST], PlayerId(1), true);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("issued card offer: {outcome:?}");
    };
    assert!(engine.priority_holder().is_none());
    let scoped_parent = engine.active_flow().stack.live_resolving().unwrap();
    let card = candidate(&engine, &offer, SPELL_LAND);
    let faces = choose_faces(&mut engine, &mut driver, &offer, card);
    let outcome = driver.submit(
        &mut engine,
        faces.player,
        faces.choose_modes(vec![faces.modes[0]]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("issued front face payment: {outcome:?}");
    };
    crate::fault_capture::arm();
    let outcome = driver.submit(
        &mut engine,
        payment.player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
        String::new(),
    );
    let notes = crate::fault_capture::notes();
    crate::fault_capture::disarm();
    let MagicOutcome::SuspendedObjectChoice(reopened) = outcome else {
        panic!("room resumed after paying for the front face: {outcome:?}. {notes:?}");
    };
    checkpoint(&engine, &mut driver, "room offer after modal spell");
    assert_eq!(
        engine.active_flow().stack.live_resolving(),
        Some(scoped_parent)
    );
    assert_eq!(reopened.candidates.len(), 1);
    assert_eq!(
        reopened.candidates[0],
        candidate(&engine, &reopened, test_support::FOREST)
    );
    assert_roots(&engine, unrelated, "room offer beneath cast spell");
    driver.commit(
        &mut engine,
        reopened.player,
        reopened.choose(reopened.candidates[0]).unwrap(),
    );
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert_eq!(
        engine
            .player(reopened.player)
            .unwrap()
            .turn_usage
            .lands_played
            .get(),
        1
    );
    assert_eq!(engine.priority_holder(), Some(reopened.player));
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
}

#[test]
fn exile_play_room_offers_unfused_split_halves() {
    play_second_spell_face(SPLIT, 23);
}

#[test]
fn exile_play_room_casts_the_adventure_face() {
    play_second_spell_face(ADVENTURE, 22);
}

#[test]
fn exile_play_room_casts_the_modal_back_spell() {
    play_second_spell_face(TWO_SPELLS, 24);
}

#[test]
fn exile_play_room_rebuilds_a_spells_announcement_modes() {
    let player = PlayerId(1);
    let (mut engine, mut driver, unrelated, outcome) =
        resolve_room([MODAL_SPELL, test_support::FOREST], player, true);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("issued card offer: {outcome:?}");
    };
    let card = candidate(&engine, &offer, MODAL_SPELL);
    let modes = choose_faces(&mut engine, &mut driver, &offer, card);
    assert_eq!(
        modes.modes,
        [crate::state::ModeId(1), crate::state::ModeId(2)]
    );
    assert_roots(&engine, unrelated, "spell announcement modes");
    checkpoint(&engine, &mut driver, "spell announcement modes");
    let second = modes.choose_modes(vec![modes.modes[1]]).unwrap();
    let MagicOutcome::SuspendedPayment(payment) =
        driver.submit(&mut engine, player, second, String::new())
    else {
        panic!("selected spell mode must quote its own payment");
    };
    let payment = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::auto_pay(),
    };
    let outcome = driver.submit(&mut engine, player, payment, String::new());
    let MagicOutcome::SuspendedObjectChoice(reopened) = outcome else {
        panic!("room resumed after the modal spell: {outcome:?}");
    };
    driver.commit(&mut engine, player, reopened.cancel());
    driver.resolve(&mut engine);
    assert_eq!(engine.player(player).unwrap().life.get(), 23);
}

#[test]
fn exile_play_room_rebuilds_a_variable_cast_on_an_opponents_turn() {
    let player = PlayerId(1);
    let opponent = PlayerId(2);
    let (mut engine, mut driver, unrelated, outcome) =
        resolve_room([VARIABLE_SPELL, test_support::FOREST], opponent, true);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("issued spell offer on the opponent's turn: {outcome:?}");
    };
    assert_eq!(
        offer.candidates,
        [candidate(&engine, &offer, VARIABLE_SPELL)]
    );
    let outcome = driver.submit(
        &mut engine,
        player,
        offer.choose(offer.candidates[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("issued variable spell quote: {outcome:?}");
    };
    assert_roots(&engine, unrelated, "variable cast");
    let outcome = driver.submit(
        &mut engine,
        player,
        variables.choose_x(1.into()).unwrap(),
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("issued variable spell targets: {outcome:?}");
    };
    assert_roots(&engine, unrelated, "variable cast target choice");
    let command = MagicCommand::ChooseTargets {
        decision_id: targets.id,
        decision_revision: targets.expected_revision,
        groups: vec![crate::TargetSelection {
            group_id: targets.groups[0].id,
            targets: vec![crate::Target::Player(opponent)],
            divisions: vec![],
        }],
    };
    let outcome = driver.submit(&mut engine, player, command, String::new());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("issued variable spell payment: {outcome:?}");
    };
    assert_roots(&engine, unrelated, "variable cast payment");
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert_eq!(engine.priority_holder(), Some(opponent));
    driver.resolve(&mut engine);
    assert_eq!(engine.player(opponent).unwrap().life.get(), 19);
}

fn play_second_spell_face(oracle: &'static str, life: i64) {
    let player = PlayerId(1);
    let (mut engine, mut driver, unrelated, outcome) =
        resolve_room([oracle, test_support::FOREST], player, true);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("issued card offer: {outcome:?}");
    };
    let card = candidate(&engine, &offer, oracle);
    let definition = engine
        .pack
        .catalog()
        .card(engine.card_definition(card).unwrap())
        .unwrap();
    let back = definition.faces[1];
    let faces = choose_faces(&mut engine, &mut driver, &offer, card);
    assert_roots(&engine, unrelated, oracle);
    let outcome = driver.submit(
        &mut engine,
        player,
        faces.choose_modes(vec![faces.modes[1]]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("issued alternate face payment: {outcome:?}");
    };
    assert_roots(&engine, unrelated, "alternate face payment");
    checkpoint(&engine, &mut driver, "alternate face payment");
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(reopened) = outcome else {
        panic!("room resumed after paying for the alternate face: {outcome:?}");
    };
    let spell = *engine.stack_objects().last().unwrap();
    let spell_state = engine.state.active_object(spell).unwrap();
    assert_eq!(
        spell_state.representation.card_like().unwrap().face.face,
        back
    );
    assert_roots(&engine, unrelated, "room after casting an alternate face");
    driver.commit(&mut engine, player, reopened.cancel());
    driver.resolve(&mut engine);
    assert_eq!(engine.player(player).unwrap().life.get(), life);
    if oracle == ADVENTURE {
        let exile = test_support::object_in(&engine, None, ZoneKind::Exile, ADVENTURE);
        assert!(crate::game::adventure_layout::exiled_main_face_is_castable(
            engine.rules_query(),
            exile,
            player,
        ));
    }
}

fn candidate(
    engine: &crate::MagicEngine,
    offer: &crate::PendingObjectChoiceDecision,
    oracle: &str,
) -> vizier_core::ObjectId {
    let definition = engine.pack.id_for_oracle(oracle).unwrap();
    offer
        .candidates
        .iter()
        .copied()
        .find(|&object| engine.card_definition(object) == Some(definition))
        .expect("offered card")
}

fn choose_faces(
    engine: &mut crate::MagicEngine,
    driver: &mut test_support::Driver,
    offer: &crate::PendingObjectChoiceDecision,
    card: vizier_core::ObjectId,
) -> crate::PendingModeDecision {
    let outcome = driver.submit(
        engine,
        offer.player,
        offer.choose(card).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedModes(faces) = outcome else {
        panic!("issued face choice: {outcome:?}");
    };
    assert_eq!(faces.modes.len(), 2);
    faces
}

#[test]
fn exile_play_room_reopens_the_offer_after_canceling_payment() {
    let (mut engine, mut driver, unrelated, land) = enter_room([SPELL, test_support::FOREST]);
    let player = land.player;
    let parent = engine.active_flow().stack.live_resolving().unwrap();
    let offer = driver.submit(
        &mut engine,
        player,
        land.choose(land.candidates[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(offer) = offer else {
        panic!("issued spell offer: {offer:?}");
    };
    let spell = offer.candidates[0];
    let payment = driver.submit(
        &mut engine,
        player,
        offer.choose(spell).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = payment else {
        panic!("issued spell payment: {payment:?}");
    };
    let revision = engine.state.revision;
    let reopened = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(reopened) = reopened else {
        panic!("reopened spell offer: {reopened:?}");
    };
    assert_eq!(reopened.candidates, [spell]);
    assert!(reopened.expected_revision > payment.expected_revision);
    assert_eq!(engine.state.revision, revision);
    assert_eq!(engine.active_flow().stack.live_resolving(), Some(parent));
    assert_roots(
        &engine,
        unrelated,
        "offer reopened after payment cancellation",
    );
    checkpoint(
        &engine,
        &mut driver,
        "offer reopened after payment cancellation",
    );
    driver.commit(&mut engine, player, reopened.cancel());
    assert!(engine.active_flow().stack.live_resolving().is_none());
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .contains(&spell)
    );
}

fn enter_room(
    cards: [&'static str; 2],
) -> (
    crate::MagicEngine,
    test_support::Driver,
    vizier_core::ObjectId,
    crate::PendingObjectChoiceDecision,
) {
    let (engine, driver, unrelated, outcome) = resolve_room(cards, PlayerId(1), false);
    let MagicOutcome::SuspendedObjectChoice(offer) = outcome else {
        panic!("issued play offer: {outcome:?}");
    };
    (engine, driver, unrelated, offer)
}

fn resolve_room(
    cards: [&'static str; 2],
    turn_player: PlayerId,
    leave_mana: bool,
) -> (
    crate::MagicEngine,
    test_support::Driver,
    vizier_core::ObjectId,
    MagicOutcome,
) {
    let (mut engine, mut driver, unrelated) = prepare_room(cards, turn_player, leave_mana);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    (engine, driver, unrelated, outcome)
}

fn prepare_room(
    cards: [&'static str; 2],
    turn_player: PlayerId,
    leave_mana: bool,
) -> (
    crate::MagicEngine,
    test_support::Driver,
    vizier_core::ObjectId,
) {
    let player = PlayerId(1);
    let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield_with_pack(
        MatchId([81; 16]),
        pack(),
        &[DEVICE, cards[0], cards[1]],
        &[],
    );
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let other_lands = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|id| engine.owner(*id) == Some(player) && !objects.contains(id))
        .collect::<Vec<_>>();
    assert_eq!(other_lands.len(), 2);
    for (object, zone, owner, command) in [
        (other_lands[0], ZoneKind::Exile, None, 100),
        (objects[1], ZoneKind::Library, Some(player), 102),
        (objects[2], ZoneKind::Library, Some(player), 103),
    ] {
        test_support::move_to_zone(
            &mut engine,
            object,
            zone,
            owner,
            ObjectRole::ZoneCard,
            command,
        );
    }
    if !leave_mana {
        test_support::move_to_zone(
            &mut engine,
            other_lands[1],
            ZoneKind::Graveyard,
            Some(player),
            ObjectRole::ZoneCard,
            101,
        );
    }
    let unrelated = test_support::object_in(&engine, None, ZoneKind::Exile, test_support::FOREST);
    for _ in 0..32 {
        if engine.active_player() == Some(turn_player) && engine.priority_holder() == Some(player) {
            break;
        }
        let (player, command) = test_support::empty_board_command(&engine);
        driver.commit(&mut engine, player, command);
    }
    assert_eq!(engine.active_player(), Some(turn_player));
    assert_eq!(engine.priority_holder(), Some(player));
    enter(&mut engine, &mut driver, objects[0]);
    (engine, driver, unrelated)
}

fn play_room(check_roots: bool) {
    let (mut engine, mut driver, unrelated, land) = enter_room([SPELL, test_support::FOREST]);
    let player = land.player;
    assert_eq!(land.candidates.len(), 1, "the spell still needs mana");
    assert_ne!(land.candidates[0], unrelated);
    let parent = engine.active_flow().stack.live_resolving().unwrap();
    if check_roots {
        assert_roots(&engine, unrelated, "first offer");
    }
    checkpoint(&engine, &mut driver, "first offer");
    let outcome = driver.submit(
        &mut engine,
        player,
        land.choose(land.candidates[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectChoice(spell) = outcome else {
        panic!("issued spell offer: {outcome:?}");
    };
    assert_eq!(engine.active_flow().stack.live_resolving(), Some(parent));
    assert_eq!(
        engine.player(player).unwrap().turn_usage.lands_played.get(),
        1
    );
    assert_eq!(spell.candidates.len(), 1);
    assert_eq!(
        engine.card_definition(spell.candidates[0]),
        engine.pack.id_for_oracle(SPELL)
    );
    if check_roots {
        assert_roots(&engine, unrelated, "offer after the land play");
    }
    checkpoint(&engine, &mut driver, "offer after the land play");
    let outcome = driver.submit(
        &mut engine,
        player,
        spell.choose(spell.candidates[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("issued normal payment: {outcome:?}");
    };
    assert_eq!(payment.player, player);
    let forest_definition = engine.pack.id_for_oracle(test_support::FOREST);
    let [forest_mana] = payment.sources.as_slice() else {
        panic!("the new Forest is the only available mana source");
    };
    let forest = forest_mana.source;
    assert_eq!(engine.card_definition(forest), forest_definition);
    assert_eq!(engine.owner(forest), Some(player));
    if check_roots {
        assert_roots(&engine, unrelated, "spell payment");
    }
    checkpoint(&engine, &mut driver, "spell payment");
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: vec![*forest_mana],
                ..Default::default()
            }),
        },
    );
    assert!(engine.state.active_object(unrelated).is_some());
    let events = &engine.batches().last().unwrap().events;
    let complete = events
        .iter()
        .position(|event| {
            matches!(
                event.kind,
                MagicEventKind::StackResolvingChanged { after: None, .. }
            )
        })
        .expect("room completed");
    assert!(events[..complete].iter().all(|event| !matches!(
        event.kind,
        MagicEventKind::PriorityChanged {
            after: crate::state::PriorityState::Window { .. },
            ..
        }
    )));
    assert_eq!(engine.stack_objects().len(), 1);
    assert!(matches!(
        &engine.state.active_object(engine.stack_objects()[0]).unwrap().role,
        ObjectRole::Spell(spell) if spell.cast_via == crate::state::CastMethod::Normal
    ));
    assert!(matches!(
        &engine.state.active_object(forest).unwrap().role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    driver.resolve(&mut engine);
    assert_eq!(engine.player(player).unwrap().life.get(), 21);
}
