//! A card that a search found stays in the other player's library while the
//! offer to cast it waits. Only the player who has the offer sees it (rule
//! 701.23a).
use std::collections::BTreeSet;

use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

use super::test_support::{self, BEARS, CARDS, Driver, FOREST};
use super::{MagicEngine, MagicOutcome};
use crate::state::{
    DecisionAuthority, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, ZoneKind,
};
use crate::{CardPack, MagicCommand, Target};

const EXPLOITATION: &str = "61ad3299-474a-400f-a1c1-b86024aca3e8";
const FOUND: &str = "00000000-0000-4000-8000-000000009981";
const CASTER: PlayerId = PlayerId(1);
const OWNER: PlayerId = PlayerId(2);
const THIRD: PlayerId = PlayerId(3);

/// The offer to cast waits. `authority` makes the decisions of the caster.
fn offer(authority: PlayerId, source_leaves: bool) -> (MagicEngine, Driver, ObjectId) {
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"61ad3299-474a-400f-a1c1-b86024aca3e8","name":"Knowledge Exploitation","layout":"normal","mana_cost":"{5}{U}{U}","type_line":"Kindred Sorcery — Rogue","oracle_text":"Prowl {3}{U} (You may cast this for its prowl cost if you dealt combat damage to a player this turn with a Rogue.)\nSearch target opponent's library for an instant or sorcery card. You may cast that card without paying its mana cost. Then that player shuffles.","keywords":["Prowl"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Generic Found Sorcery","layout":"normal","mana_cost":"{2}{U}","type_line":"Sorcery","oracle_text":"Draw a card.","keywords":[],"produced_mana":null}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("card pack");
    let definition = |oracle| pack.id_for_oracle(oracle).expect("definition");
    let filler = vec![definition(BEARS); 5];
    let players = [CASTER, OWNER, THIRD];
    let topology = crate::state::TopologyDescriptor {
        players: players
            .into_iter()
            .enumerate()
            .map(|(seat, player)| crate::state::PlayerTopology {
                seat: crate::state::SeatId(u32::try_from(seat).expect("seat")),
                player,
                starting_life: CheckedI64::new(20),
            })
            .collect(),
        teams: Vec::new(),
        active_player: CASTER,
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let decks = vec![
        (
            CASTER,
            [vec![definition(EXPLOITATION)], filler.clone()].concat(),
        ),
        (
            OWNER,
            [
                vec![definition(FOUND), definition(FOREST)],
                filler[..4].to_vec(),
            ]
            .concat(),
        ),
        (THIRD, [vec![definition(FOREST)], filler.clone()].concat()),
    ];
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"offered-library1"),
        [23; 32],
        pack,
        &topology,
        decks,
        6,
    )
    .expect("three-player game");
    let in_hand = |engine: &MagicEngine, player, oracle| {
        let definition = engine.pack.id_for_oracle(oracle).expect("definition");
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == Some(definition))
            .expect("card in hand")
    };
    for (command, player, oracle) in [
        (900, OWNER, FOREST),
        (901, OWNER, FOUND),
        (902, THIRD, FOREST),
    ] {
        let card = in_hand(&engine, player, oracle);
        test_support::move_to_zone(
            &mut engine,
            card,
            ZoneKind::Library,
            Some(player),
            ObjectRole::ZoneCard,
            command,
        );
    }
    // The source of the mana and of the control is a permanent, which every
    // player sees. A card in a hand is no source that a player can be told of.
    let permanent = in_hand(&engine, CASTER, BEARS);
    let role = test_support::settled_permanent(&engine, CASTER);
    test_support::move_to_zone(
        &mut engine,
        permanent,
        ZoneKind::Battlefield,
        None,
        role,
        903,
    );
    let permanent = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let source = ObjectReference::Live(permanent);
    if authority != CASTER {
        engine
            .state
            .instances
            .get_mut(engine.state.root_game)
            .expect("root game")
            .decision_authority
            .insert(
                CASTER,
                DecisionAuthority::ControlledBy {
                    player: authority,
                    source: source.clone(),
                },
            );
    }
    settle(&mut engine);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    // Mana for the spell, without the unlimited mana that a root refuses.
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&CASTER)
        .expect("caster")
        .mana
        .push(ManaUnit {
            kind: ManaKind::Blue,
            amount: 7.into(),
            source,
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
    if source_leaves {
        // The permanent that made the mana returns to its owner's hand, and
        // is a new object there (rule 400.7).
        test_support::move_to_zone(
            &mut engine,
            permanent,
            ZoneKind::Hand,
            Some(CASTER),
            ObjectRole::ZoneCard,
            904,
        );
    }
    settle(&mut engine);
    let spell = in_hand(&engine, CASTER, EXPLOITATION);
    let outcome = driver.submit(
        &mut engine,
        CASTER,
        MagicCommand::CastSpell { object: spell },
        "cast".to_owned(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("target opponent: {outcome:?}");
    };
    let command = targets
        .choose_single(Target::Player(OWNER))
        .expect("opponent");
    // The floating unit pays the whole cost.
    let outcome = driver.submit(&mut engine, targets.player, command, "target".to_owned());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment under {authority:?}: {outcome:?}");
    };
    let paid = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::game::ManaPaymentChoice::Pay(crate::game::PaymentSelection {
            floating: vec![0; 7],
            ..crate::game::PaymentSelection::default()
        }),
    };
    let outcome = driver.submit(&mut engine, payment.player, paid, "pay".to_owned());
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment of {:?} under {authority:?}, units {:?}: {outcome:?}",
        payment.player,
        engine.choosable_floating()
    );
    driver.next_command += 1;
    // Resolve to the search, take the card and stop at the offer.
    for _ in 0..8 {
        let crate::state::PriorityState::Window { holder, .. } = engine.active_flow().priority
        else {
            panic!("priority before the search");
        };
        let outcome = driver.submit(
            &mut engine,
            holder,
            MagicCommand::PassPriority,
            "resolve".to_owned(),
        );
        match outcome {
            MagicOutcome::Committed(_) => driver.next_command += 1,
            MagicOutcome::SuspendedObjectGroup(search) => {
                let card = search.candidates[0];
                let command = search.choose(vec![card]).expect("found card");
                let outcome = driver.submit(&mut engine, search.player, command, "find".to_owned());
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                    "offer: {outcome:?}"
                );
                return (engine, driver, card);
            }
            other => panic!("resolution: {other:?}"),
        }
    }
    panic!("no search");
}

/// Makes the state that a test wrote by hand the start of the record.
fn settle(engine: &mut MagicEngine) {
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

fn view(engine: &MagicEngine, viewer: PlayerId) -> crate::PlayerView {
    seen(engine, viewer).1
}

fn seen(engine: &MagicEngine, viewer: PlayerId) -> (crate::ViewerProjection, crate::PlayerView) {
    let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.pack.ruleset().hash(),
            content: engine.pack.canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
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
        .unwrap_or_else(|error| panic!("view of {viewer:?}: {error:?}"));
    (projection, view)
}

/// The library cards that the view names: in its zones and in its graph.
fn library_cards(view: &crate::PlayerView) -> usize {
    let zones: usize = view
        .view()
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Library)
        .map(|zone| zone.cards.len())
        .sum();
    zones + view.recipient().graph().visible_library.len()
}

fn known_positions(view: &crate::PlayerView) -> usize {
    [CASTER, OWNER, THIRD]
        .into_iter()
        .filter_map(|player| view.recipient().knowledge().library(player))
        .map(|library| library.record().positions.len())
        .sum()
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let (projection, view) = seen(engine, viewer);
    let graph = view.recipient().graph();
    let truth = test_support::recipient_audit_truth(engine, &projection, &view);
    MagicEngine::from_semantic_graph(
        MatchId([91; 16]),
        [92; 32],
        engine.pack.clone(),
        graph,
        &truth,
    )
    .unwrap_or_else(|error| panic!("root of {viewer:?}: {error:?}"))
}

#[test]
fn only_the_player_with_the_offer_sees_the_found_library_card() {
    // The second run gives the caster's decisions to the third player (rule
    // 723.5), who then sees what the caster sees.
    for authority in [CASTER, THIRD] {
        for accept in [true, false] {
            let (mut engine, mut driver, card) = offer(authority, false);
            driver.checkpoint(&engine);
            for viewer in [CASTER, OWNER, THIRD] {
                let view = view(&engine, viewer);
                let sees = viewer == authority;
                assert_eq!(
                    library_cards(&view) > 0,
                    sees,
                    "{viewer:?} under {authority:?}"
                );
                assert_eq!(known_positions(&view), 0, "{viewer:?}");
            }
            // A root is built for a player who acts for themself. The
            // constructor restores no control of one player by another.
            if authority == CASTER {
                for viewer in [OWNER, THIRD] {
                    if !view(&engine, viewer)
                        .recipient()
                        .graph()
                        .is_private_wait_for(viewer)
                    {
                        root(&engine, viewer);
                    }
                }
                let mut rebuilt = root(&engine, CASTER);
                let pending = rebuilt
                    .pending_object_choice_decision()
                    .expect("rebuilt offer");
                let meta = crate::MagicCommandMeta {
                    player: pending.player,
                    ..rebuilt.in_flight.as_ref().expect("cursor").meta
                };
                let command = pending.choose(pending.candidates[0]).expect("offered card");
                let outcome = rebuilt.submit(meta, command);
                assert!(outcome.accepted_boundary(), "root cast: {outcome:?}");
            }

            let decision = engine.pending_object_choice_decision().expect("offer");
            let command = if accept {
                decision.choose(card).expect("offered card")
            } else {
                decision.cancel()
            };
            let outcome = driver.submit(&mut engine, decision.player, command, String::new());
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            for viewer in [CASTER, OWNER, THIRD] {
                assert_eq!(library_cards(&view(&engine, viewer)), 0, "{viewer:?}");
            }
        }
    }
}

#[test]
fn mana_of_a_source_that_went_to_a_hand_gives_no_player_that_card() {
    let (engine, _, _) = offer(CASTER, true);
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(CASTER)));
    for viewer in [CASTER, OWNER, THIRD] {
        let view = view(&engine, viewer);
        // The paid cost names the permanent as it was, not the card in the hand.
        let payments = format!("{:?}", view.recipient().graph().stack);
        assert!(payments.contains("Snapshot"), "{viewer:?}: {payments}");
        if viewer != CASTER {
            let names_a_hand_card = view.view().zones.iter().any(|zone| {
                zone.kind == ZoneKind::Hand && zone.owner == Some(CASTER) && !zone.cards.is_empty()
            });
            assert!(!names_a_hand_card, "{viewer:?} of {hand:?}");
        }
        // A player who only waits gets no root to continue from.
        if !view.recipient().graph().is_private_wait_for(viewer) {
            root(&engine, viewer);
        }
    }
}
