use super::*;
use crate::game::test_support::{FOREST, engine_with_decks, move_batch_to_zone, move_to_zone};
use crate::game::{MagicCommandMeta, MagicOutcome};
use crate::state::{DamageState, PermanentState, RuleTag, exile_record};
use vizier_core::CheckedI64;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn commit(engine: &mut crate::game::MagicEngine, command: u64, mutation: MagicEventKind) {
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![mutation],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

/// A read yields the cards of one record, whatever else is in exile, and the
/// entry of a card ends as that card leaves exile (rules 400.7 and 607.2a).
#[test]
fn a_record_names_its_cards_among_a_thousand_others() {
    let deck = [FOREST; 510];
    let mut engine = engine_with_decks(MatchId(*b"exile-record0001"), &deck, &deck);
    let library = |engine: &crate::game::MagicEngine, player| {
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(player))))
            .to_vec()
    };
    let holder = library(&engine, 1)[0];
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        holder,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(1),
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        1,
    );
    let holder = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    for (command, player) in [(2, 1), (3, 2)] {
        let cards = library(&engine, player);
        move_batch_to_zone(
            &mut engine,
            &cards,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            command,
        );
    }
    let exiled = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .to_vec();
    assert!(exiled.len() > 1_000);
    let linked = [exiled[3], exiled[900]];
    let record = entries(&engine.state, holder, &linked).expect("record entries");
    commit(&mut engine, 4, record);

    let source = ObjectReference::Live(holder);
    let mut expected = linked.to_vec();
    expected.sort_unstable();
    assert_eq!(exile_record::cards(&engine.state, &source), expected);

    move_to_zone(
        &mut engine,
        linked[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        5,
    );
    assert_eq!(exile_record::cards(&engine.state, &source), vec![linked[1]]);
    let host = engine.state.objects().get(holder).expect("holder");
    assert_eq!(
        host.designations
            .iter()
            .filter(|entry| entry.kind == exile_record::EXILED_WITH_DESIGNATION)
            .count(),
        1
    );
}

/// CR 607.3. Three arrivals recorded on a single incarnation have two
/// distinct owners. Start after those arrivals and resolve the printed
/// departure trigger, including both private choices and a checkpoint.
#[test]
fn repeated_exiles_visit_each_owner_once_in_turn_order() {
    for library_size in [0, 1, 5] {
        repeated_exiles(library_size);
    }
}

fn repeated_exiles(library_size: usize) {
    use crate::game::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
    use crate::{
        MagicCommand, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup, Target,
    };

    let pack = node_fixture_pack(include_str!(
        "../../tests/printed_recipient_roots/linked_owner.jsonl"
    ));
    let a = PlayerId(1);
    let b = PlayerId(2);
    let ship = "bde67dfb-706b-4942-a365-984ea6e97a2b";
    let destroy = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
    let land = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
    let bear = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    let mut rows = vec![
        (ship, a, ZoneKind::Hand),
        (destroy, a, ZoneKind::Hand),
        (land, a, ZoneKind::Battlefield),
        (land, a, ZoneKind::Battlefield),
        (bear, b, ZoneKind::Graveyard),
        (bear, b, ZoneKind::Graveyard),
        (bear, a, ZoneKind::Graveyard),
    ];
    for (player, amount) in [(a, 5), (b, library_size)] {
        rows.extend(std::iter::repeat_n(
            (land, player, ZoneKind::Library),
            amount,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([183; 16]),
        [183; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    // Begin after the Vehicle's arrival. Puzzle placement would need to
    // retain its optional target choice without an issuing command.
    let request = crate::state::ZoneChangeRequest::move_to(
        object_in(&engine, Some(a), ZoneKind::Hand, ship),
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        crate::state::RegionPlacement::Top,
        crate::game::test_support::settled_permanent(&engine, a),
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    let holder = object_in(&engine, None, ZoneKind::Battlefield, ship);
    let exile = engine.location(ZoneKind::Exile, None);
    for (command, owner) in [(1, b), (3, b), (5, a)] {
        let card = object_in(&engine, Some(owner), ZoneKind::Graveyard, bear);
        move_to_zone(
            &mut engine,
            card,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            command,
        );
        let linked = *engine.objects_in(exile).last().unwrap();
        let record = entries(&engine.state, holder, &[linked]).unwrap();
        commit(&mut engine, command + 1, record);
    }
    let cards = engine.objects_in(exile).to_vec();
    assert_eq!(cards.len(), 3);
    let mut driver = Driver::new();
    driver.next_command = 7;
    driver.enter_main(&mut engine);
    let field = engine.location(ZoneKind::Battlefield, None);
    for source in engine.objects_in(field).to_vec() {
        if source != holder {
            driver.commit(
                &mut engine,
                a,
                MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        counters_removed: None,
                        sacrifice: None,
                    },
                },
            );
        }
    }
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, destroy);
    driver.cast_target(&mut engine, a, spell, Target::Object(holder));
    for _ in 0..3 {
        assert!(matches!(
            driver.pass_holder(&mut engine),
            MagicOutcome::Committed(_)
        ));
    }
    let count = |game: &MagicEngine, player| {
        game.objects_in(game.location(ZoneKind::Library, Some(player)))
            .len()
    };
    let before = [count(&engine, a), count(&engine, b)];
    let mut outcome = driver.pass_holder(&mut engine);
    for (player, other, available) in [(a, b, before[0]), (b, a, before[1])] {
        if available == 0 {
            continue;
        }
        // No manifest or graveyard move may precede the last private answer.
        assert_eq!([count(&engine, a), count(&engine, b)], before);
        assert_eq!(engine.objects_in(field).len(), 2);
        assert_recipient_roots(&engine);
        let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
            panic!("expected a library choice for {player:?}");
        };
        assert_eq!((choice.player, choice.authority), (player, player));
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        assert_eq!(choice.candidates.len(), available.min(2));
        assert!(engine.project(other).object_group.is_none());
        let library = engine.location(ZoneKind::Library, Some(player));
        assert!(
            choice
                .candidates
                .iter()
                .all(|id| engine.objects_in(library).contains(id))
        );
        driver.checkpoint(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        outcome = driver.submit(
            &mut engine,
            player,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: vec![choice.candidates[0]],
            },
            String::new(),
        );
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.objects_in(exile), cards);
    assert_eq!(
        engine.objects_in(field).len(),
        3 + usize::from(before[1] > 0)
    );
    assert_eq!(count(&engine, a), before[0] - 2);
    assert_eq!(count(&engine, b), before[1].saturating_sub(2));
    let mut performed = Vec::new();
    for event in &engine.batches().last().unwrap().events {
        if let MagicEventKind::KeywordActionPerformed {
            action: crate::state::PerformedKeywordAction::ManifestDread,
            player,
            ..
        } = &event.kind
        {
            performed.push(*player);
        }
    }
    // CR 701.62b includes the empty-library visit.
    assert_eq!(performed, [a, b]);
    assert_recipient_roots(&engine);
}
