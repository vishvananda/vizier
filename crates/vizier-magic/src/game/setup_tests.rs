use super::*;
use crate::state::{MagicEventKind, VisibilityScope};
use crate::{CommandOrigin, CommandRejection, MagicCommand, MagicCommandMeta, MagicOutcome};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const ANTE_CARD: &str = r#"{"id":null,"oracle_id":"9e0ed4b0-28b5-44be-ab83-f1e8eb07138d","name":"Contract from Below","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\nDiscard your hand, ante the top card of your library, then draw seven cards.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["B"],"color_identity":["B"],"color_indicator":null,"games":["paper"],"set":"2ED","collector_number":"97","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

#[test]
fn standard_setup_rejects_ante_only_cards() {
    let pack = CardPack::from_json_lines(ANTE_CARD).expect("pack");
    let contract = pack.id_for_name("Contract from Below").expect("contract");
    let result = MagicEngine::new(
        MatchId(*b"ante-reject-0001"),
        [3; 32],
        pack,
        [(PlayerId(1), vec![contract]), (PlayerId(2), vec![contract])],
    );
    assert!(matches!(result, Err(SetupError::AnteRequired)));
}

#[test]
fn semantic_root_accepts_a_card_brought_in_after_non_ante_admission() {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{ANTE_CARD}"))
        .expect("pack with an ante card");
    let mountain = pack.id_for_name("Mountain").expect("mountain");
    let contract = pack.id_for_name("Contract from Below").expect("contract");
    let players = [PlayerId(1), PlayerId(2)];
    let topology = TopologyDescriptor::standard_two_player(players, 20.into());
    let opening = players.map(|player| (player, crate::state::OpeningHandState::new(7, 0)));
    let root = MagicEngine::new_with_semantic_opening_and_outside_game(
        MatchId(*b"ante-root-import"),
        [6; 32],
        pack,
        &topology,
        vec![
            (players[0], vec![mountain, contract]),
            (players[1], vec![mountain; 2]),
        ],
        vec![(players[0], Vec::new()), (players[1], Vec::new())],
        &opening,
    )
    .expect("current physical inventory may include a brought-in ante card");
    assert_eq!(
        root.objects_in(root.location(ZoneKind::Library, Some(players[0])))
            .len(),
        2
    );
}

#[test]
fn shuffled_ante_setup_antes_before_dealing_and_replays() {
    let pack = CardPack::from_json_lines(ANTE_CARD).expect("pack");
    let contract = pack.id_for_name("Contract from Below").expect("contract");
    let engine = MagicEngine::new_shuffled_ante_match(
        MatchId(*b"ante-shuffle-001"),
        [4; 32],
        pack,
        [
            (PlayerId(1), vec![contract; 3]),
            (PlayerId(2), vec![contract; 3]),
        ],
        1,
    )
    .expect("ante match");

    let setup = &engine.batches[0];
    assert_eq!(setup.events.len(), 4);
    assert!(matches!(
        setup.events[0].kind,
        MagicEventKind::RegionShuffled(_)
    ));
    assert!(matches!(
        setup.events[1].kind,
        MagicEventKind::RegionShuffled(_)
    ));
    assert!(matches!(
        setup.events[2].kind,
        MagicEventKind::ZoneChanged(_)
    ));
    assert!(matches!(
        setup.events[3].kind,
        MagicEventKind::ZoneChanged(_)
    ));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Ante, None))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        1
    );
    let replay = MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
        .expect("setup replay");
    assert_eq!(replay, *engine.state());
}

#[test]
fn opening_and_ante_cards_name_their_own_zone_change_event() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let definition = pack.id_for_name("Mountain").expect("land");
    for ante in [false, true] {
        let players = [
            (PlayerId(1), vec![definition; 10]),
            (PlayerId(2), vec![definition; 10]),
        ];
        let engine = if ante {
            MagicEngine::new_shuffled_ante_match(
                MatchId([61; 16]),
                [62; 32],
                pack.clone(),
                players,
                7,
            )
        } else {
            MagicEngine::new_shuffled_complete_match(
                MatchId([61; 16]),
                [62; 32],
                pack.clone(),
                players,
                7,
            )
        }
        .expect("shuffled setup");
        let mut moves = 0;
        for event in engine.batches.iter().flat_map(|batch| &batch.events) {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                moves += 1;
                for transition in &batch.transitions {
                    assert_eq!(transition.last_known.observed_at, event.sequence);
                    for successor in &transition.successors {
                        assert_eq!(successor.object.provenance.created_by, event.sequence);
                    }
                }
            }
        }
        assert_eq!(moves, if ante { 2 } else { 1 });
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("setup replay"),
            engine.state
        );
    }
}

#[test]
fn playtest_setup_enables_ante_for_ante_only_cards() {
    let pack = CardPack::from_json_lines(ANTE_CARD).expect("pack");
    let contract = pack.id_for_name("Contract from Below").expect("contract");
    let engine = MagicEngine::new_shuffled_playtest_match(
        MatchId(*b"ante-playtest-01"),
        [5; 32],
        pack,
        [
            (PlayerId(1), vec![contract; 3]),
            (PlayerId(2), vec![contract; 3]),
        ],
        1,
    )
    .expect("playtest match");

    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Ante, None))
            .len(),
        2
    );
    assert!([PlayerId(1), PlayerId(2)].into_iter().all(|player| {
        engine
            .player(player)
            .is_some_and(|state| state.unlimited_mana)
    }));
}

#[test]
fn shuffled_setup_records_and_replays_every_private_rng_draw() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("mountain");
    let bolt = pack
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .expect("bolt");
    let deck = (0..10)
        .map(|index| if index % 2 == 0 { mountain } else { bolt })
        .collect::<Vec<_>>();
    let engine = MagicEngine::new_shuffled_complete_match(
        MatchId(*b"setup-shuffle-01"),
        [7; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck.clone())],
        3,
    )
    .expect("shuffled match");

    assert_eq!(engine.batches.len(), 1);
    let setup = &engine.batches[0];
    assert_eq!(setup.command, ClientCommandId(1));
    assert_eq!(setup.events.len(), 3);
    for event in &setup.events[..2] {
        assert_eq!(event.visibility, VisibilityScope::Private);
        let MagicEventKind::RegionShuffled(shuffle) = &event.kind else {
            panic!("private setup event must be a shuffle");
        };
        assert_eq!(shuffle.draws.len(), 9);
        assert_eq!(
            shuffle
                .draws
                .iter()
                .map(|draw| draw.domain)
                .collect::<Vec<_>>(),
            (2..=10).rev().collect::<Vec<_>>()
        );
        assert_eq!(shuffle.before_identity_epoch, 0);
        assert_eq!(shuffle.after_identity_epoch, 1);
    }
    assert!(matches!(
        setup.events[2].kind,
        MagicEventKind::ZoneChanged(_)
    ));
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(player)))
                .len(),
            7
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .len(),
            3
        );
        let view = engine.project(player);
        assert_eq!(
            view.players
                .iter()
                .find(|visible| visible.id == player)
                .expect("viewer")
                .hand
                .len(),
            3
        );
        assert!(
            view.players
                .iter()
                .find(|visible| visible.id != player)
                .expect("opponent")
                .hand
                .is_empty()
        );
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("setup replay"),
        engine.state
    );

    let mut corrupt = engine.batches.clone();
    let MagicEventKind::RegionShuffled(shuffle) = &mut corrupt[0].events[0].kind else {
        panic!("shuffle event");
    };
    shuffle.draws[0].result ^= 1;
    assert!(MagicEngine::production_replay(engine.initial_state().clone(), &corrupt).is_err());
}

#[test]
fn playtest_format_casts_colored_and_generic_costs_without_pool_entries() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .expect("Grizzly Bears");
    let first = PlayerId(1);
    let second = PlayerId(2);
    let topology = TopologyDescriptor::standard_two_player([first, second], 20_i64.into());
    let mut engine = MagicEngine::new_topology_configured(
        MatchId([19; 16]),
        [23; 32],
        pack,
        &topology,
        vec![(first, vec![bears]), (second, vec![bears])],
        SetupOptions {
            starting_player_chooser: None,
            semantic_opening: None,
            opening_hand: 1,
            hand_sizes: &[],
            opening_hands_kept: true,
            unlimited_mana: true,
            format_hash: None,
        },
    )
    .expect("playtest match");
    let creature = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: first,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: creature },
    );

    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    assert!(engine.player(first).expect("player").mana.is_empty());
    let stack_object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::Spell(spell) = &engine
        .state
        .objects()
        .get(stack_object)
        .expect("stack object")
        .role
    else {
        panic!("cast must create a spell");
    };
    assert_eq!(spell.payment.payments.len(), 2);
    assert!(spell.payment.payments.iter().all(|payment| {
        payment.source == RulesSource::Format(super::super::mana::UNLIMITED_MANA_RULE)
    }));
}
/// A zero-cost artifact must cast and resolve in a main phase.
///
/// It faulted while applying its events, which quarantines the match: the
/// player is left with a dead pass button and no way back.
#[test]
fn casting_a_zero_cost_artifact_in_a_main_phase_commits() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let mox = pack
        .id_for_oracle("824597b8-c89a-47ec-8526-7efc6e24ef0e")
        .expect("Mox Pearl");
    let first = PlayerId(1);
    let second = PlayerId(2);
    let topology = TopologyDescriptor::standard_two_player([first, second], 20_i64.into());
    let mut engine = MagicEngine::new_topology_configured(
        MatchId([31; 16]),
        [37; 32],
        pack,
        &topology,
        vec![(first, vec![mox, mox]), (second, vec![mox, mox])],
        SetupOptions {
            starting_player_chooser: None,
            semantic_opening: None,
            opening_hand: 1,
            hand_sizes: &[],
            opening_hands_kept: true,
            unlimited_mana: true,
            format_hash: None,
        },
    )
    .expect("playtest match");

    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: first,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "casting a zero-cost artifact: {outcome:?}"
    );
}

/// Upkeep permits instants, but refuses every sorcery-speed play.
///
/// The offer and command paths must agree. Accepting an offered Mox during
/// upkeep used to fault while applying its events and quarantine the match.
#[test]
fn upkeep_offers_only_instant_speed_spells() {
    crate::game::flash_cleanup_tests::original_cast_window_is_locked_and_cleanup_trigger_uses_stack(
    );
    crate::game::flash_cleanup_tests::back_face_timing_and_entry_follow_the_face_that_was_cast();
    assert_flash_creature_is_offered_and_cast_during_upkeep();
    assert_adventure_instant_is_offered_during_upkeep();
    let pack = crate::game::test_support::supported_playtest_pack();
    let mox = pack
        .id_for_oracle("824597b8-c89a-47ec-8526-7efc6e24ef0e")
        .expect("Mox Pearl");
    let armageddon = pack
        .id_for_oracle("c9ed8b01-959a-47d6-891e-0abbdccf6e4f")
        .expect("Armageddon");
    let bolt = pack
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .expect("Lightning Bolt");
    let plains = pack
        .id_for_oracle("bc71ebf6-2056-41f7-be35-b2e5c34afa99")
        .expect("Plains");
    let first = PlayerId(1);
    let second = PlayerId(2);
    let topology = TopologyDescriptor::standard_two_player([first, second], 20_i64.into());
    let mut engine = MagicEngine::new_topology_configured(
        MatchId([21; 16]),
        [29; 32],
        pack,
        &topology,
        vec![
            (first, vec![mox, armageddon, bolt, plains]),
            (second, vec![mox, armageddon, bolt, plains]),
        ],
        SetupOptions {
            starting_player_chooser: None,
            semantic_opening: None,
            opening_hand: 4,
            hand_sizes: &[],
            opening_hands_kept: true,
            unlimited_mana: true,
            format_hash: None,
        },
    )
    .expect("playtest match");

    // Move the match to the upkeep step, where only instant-speed play
    // is legal, and hand the player priority there.
    let flow = engine.active_flow_id();
    let revision = engine.state.revision;
    let active_flow = engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .expect("root game")
        .flows
        .get_mut(flow)
        .expect("root flow");
    active_flow.turn.phase = crate::state::PhaseKind::Beginning;
    active_flow.turn.step = Some(crate::state::StepKind::Upkeep);
    active_flow.priority = crate::state::PriorityState::Window {
        holder: first,
        started_with: first,
        passed: Vec::new(),
        revision,
    };

    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)));
    let object_for = |definition| {
        hand.iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .expect("card in hand")
    };
    let mox = object_for(mox);
    let armageddon = object_for(armageddon);
    let bolt = object_for(bolt);
    let plains = object_for(plains);

    assert!(!engine.can_offer_cast(first, mox));
    assert!(!engine.can_offer_cast(first, armageddon));
    assert!(
        engine
            .project(first)
            .actions
            .iter()
            .all(|offer| { offer.kind != super::super::VisibleActionKind::PlayLand })
    );
    assert!(engine.can_offer_cast(first, bolt));

    let artifact = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: first,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: mox },
    );
    assert!(
        matches!(
            artifact,
            MagicOutcome::Rejected(CommandRejection::SorceryTiming)
        ),
        "artifact upkeep result: {artifact:?}"
    );
    assert!(
        matches!(
            engine.submit(
                MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: ClientCommandId(2),
                    actor: ActorId(1),
                    player: first,
                    base_revision: engine.state.revision,
                    origin: CommandOrigin::Player,
                },
                MagicCommand::CastSpell { object: armageddon },
            ),
            MagicOutcome::Rejected(CommandRejection::SorceryTiming)
        ),
        "a sorcery was accepted during upkeep"
    );
    assert!(
        matches!(
            engine.submit(
                MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: ClientCommandId(3),
                    actor: ActorId(1),
                    player: first,
                    base_revision: engine.state.revision,
                    origin: CommandOrigin::Player,
                },
                MagicCommand::PlayLand { object: plains },
            ),
            MagicOutcome::Rejected(CommandRejection::LandTiming)
        ),
        "a land was accepted during upkeep"
    );
    assert!(
        matches!(
            engine.submit(
                MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: ClientCommandId(4),
                    actor: ActorId(1),
                    player: first,
                    base_revision: engine.state.revision,
                    origin: CommandOrigin::Player,
                },
                MagicCommand::CastSpell { object: bolt },
            ),
            MagicOutcome::Suspended(_)
        ),
        "an instant was not accepted during upkeep"
    );
}

fn assert_adventure_instant_is_offered_during_upkeep() {
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000009987","name":"Test Scholar // Quick Study","layout":"adventure","card_faces":[{"name":"Test Scholar","mana_cost":"{2}{U}","type_line":"Creature — Human Wizard","power":"2","toughness":"2"},{"name":"Quick Study","mana_cost":"{U}","type_line":"Instant — Adventure","oracle_text":"Target player mills four cards. (Then exile this card. You may cast the creature later from exile.)"}]}"#;
    let pack = CardPack::from_json_lines(cards).expect("Adventure card");
    let healer = pack
        .id_for_name("Test Scholar // Quick Study")
        .expect("scholar");
    let first = PlayerId(1);
    let second = PlayerId(2);
    let topology = TopologyDescriptor::standard_two_player([first, second], 20_i64.into());
    let mut engine = MagicEngine::new_topology_configured(
        MatchId([23; 16]),
        [31; 32],
        pack,
        &topology,
        vec![(first, vec![healer]), (second, vec![healer])],
        SetupOptions {
            starting_player_chooser: None,
            semantic_opening: None,
            opening_hand: 1,
            hand_sizes: &[],
            opening_hands_kept: true,
            unlimited_mana: true,
            format_hash: None,
        },
    )
    .expect("Adventure match");
    let flow = engine.active_flow_id();
    let revision = engine.state.revision;
    let active_flow = engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .expect("root game")
        .flows
        .get_mut(flow)
        .expect("root flow");
    active_flow.turn.phase = crate::state::PhaseKind::Beginning;
    active_flow.turn.step = Some(crate::state::StepKind::Upkeep);
    active_flow.priority = crate::state::PriorityState::Window {
        holder: first,
        started_with: first,
        passed: Vec::new(),
        revision,
    };
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)))[0];
    assert!(engine.can_offer_cast(first, card));
    assert!(matches!(
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(1),
                player: first,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::CastSpell { object: card },
        ),
        MagicOutcome::SuspendedModes(_)
    ));
}

fn assert_flash_creature_is_offered_and_cast_during_upkeep() {
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009985","name":"Flash Knight","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Knight","oracle_text":"Flash (You may cast this spell any time you could cast an instant.)","power":"2","toughness":"2","keywords":["Flash"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009986","name":"Plain Knight","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Knight","oracle_text":"","power":"2","toughness":"2"}"#,
    );
    let pack = CardPack::from_json_lines(cards).expect("compile Oracle cards");
    let flash = pack.id_for_name("Flash Knight").expect("flash knight");
    let plain = pack.id_for_name("Plain Knight").expect("plain knight");
    let first = PlayerId(1);
    let second = PlayerId(2);
    let topology = TopologyDescriptor::standard_two_player([first, second], 20_i64.into());
    let mut engine = MagicEngine::new_topology_configured(
        MatchId([22; 16]),
        [30; 32],
        pack,
        &topology,
        vec![(first, vec![flash, plain]), (second, vec![flash, plain])],
        SetupOptions {
            starting_player_chooser: None,
            semantic_opening: None,
            opening_hand: 2,
            hand_sizes: &[],
            opening_hands_kept: true,
            unlimited_mana: true,
            format_hash: None,
        },
    )
    .expect("playtest match");

    let flow = engine.active_flow_id();
    let revision = engine.state.revision;
    let active_flow = engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .expect("root game")
        .flows
        .get_mut(flow)
        .expect("root flow");
    active_flow.turn.phase = crate::state::PhaseKind::Beginning;
    active_flow.turn.step = Some(crate::state::StepKind::Upkeep);
    active_flow.priority = crate::state::PriorityState::Window {
        holder: first,
        started_with: first,
        passed: Vec::new(),
        revision,
    };

    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)));
    let object_for = |definition| {
        hand.iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .expect("card in hand")
    };
    let flash = object_for(flash);
    let plain = object_for(plain);
    assert!(engine.can_offer_cast(first, flash));
    assert!(!engine.can_offer_cast(first, plain));
    assert!(matches!(
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(1),
                player: first,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::CastSpell { object: plain },
        ),
        MagicOutcome::Rejected(CommandRejection::SorceryTiming)
    ));
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(2),
            actor: ActorId(1),
            player: first,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: flash },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
