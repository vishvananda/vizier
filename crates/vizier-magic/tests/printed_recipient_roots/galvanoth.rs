//! Private inspection and a spell offered during resolution (608.2g).
use crate::common::{advance_quietly, issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticReferenceGraph,
    SimulationError, Target,
};

const SOURCE: &str = include_str!("galvanoth.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAST: &str = "0b4fa1ba-9597-4db1-a77c-975ed839f57f";
const RAIN: &str = "6e880df6-fc00-43d2-a9c8-f575f40b78c6";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn upkeep(library: &[&str], land: bool) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(BEAST, A, ZoneKind::Battlefield),
        card(BEARS, B, ZoneKind::Library),
        card(BEARS, B, ZoneKind::Library),
    ];
    cards.extend(library.iter().map(|name| card(name, A, ZoneKind::Library)));
    if land {
        cards.push(card(FOREST, B, ZoneKind::Battlefield));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([80; 16]),
        [80; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.draw_cast_source.is_none());
        })
        .unwrap();
    }
    let mut id = 1;
    for _ in 0..64 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        let stack = context
            .objects_in(context.location(ZoneKind::Stack, None).unwrap())
            .unwrap();
        if !stack.is_empty() {
            assert_eq!(turn.normal_turn_player, A);
            assert_eq!(turn.step, Some(StepKind::Upkeep));
            assert_eq!(stack.len(), 1);
            return game;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("expected the upkeep trigger")
}

fn look_wait(game: &mut MagicEngine) {
    let mut id = 100;
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    let outcome = pass(game, &mut id);
    // A pass can commit the start of resolution before the choice.
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    let pending = game
        .pending_value_decision()
        .expect("resolution must wait for a value");
    assert_eq!((pending.player, pending.authority), (A, A));
}

// A concealed wait carries the fact that A must act. No identity, position,
// candidate or executable private continuation belongs to B.
fn private_root(game: &MagicEngine, check: impl FnOnce(&SemanticReferenceGraph)) -> MagicEngine {
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert!(graph.visible_library.is_empty());
        assert!(graph.library_cast_sources.is_empty());
        assert!(graph.draw_cast_source.is_none());
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.pending_value_choice.is_none());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
        assert!(graph.revealed_draw.is_none());
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    root_with_graph(game, A, |graph| {
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert!(graph.revealed_draw.is_none());
        check(graph);
    })
    .unwrap()
}

fn inspect(game: &mut MagicEngine, yes: bool) -> MagicOutcome {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(pending.authority, A);
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        A,
        &MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::Bool(yes),
        },
    )
}

fn looked_at(game: &MagicEngine, top: &str, eligible: bool) -> MagicEngine {
    let definition = game.card_pack().id_for_oracle(top).unwrap();
    let restored = private_root(game, |graph| {
        let choice = graph.pending_object_choice.as_ref().unwrap();
        let [row] = choice.inspected.as_slice() else {
            panic!("only the top card is inspected")
        };
        assert_eq!(row.owner, A);
        assert_eq!(row.depth, Some(0));
        assert_eq!(row.definition, definition);
        let source = graph.draw_cast_source.as_ref().unwrap();
        assert_eq!(source.count, 1);
        assert_eq!(source.drawn, [row.handle]);
        assert_eq!(source.selected, None);
        if eligible {
            assert_eq!(choice.candidates, [row.handle]);
        } else {
            assert!(choice.candidates.is_empty());
        }
    });
    let choice = restored.pending_object_choice_decision().unwrap();
    assert_eq!(choice.authority, A);
    let card = object_in(&restored, Some(A), ZoneKind::Library, top);
    assert_eq!(choice.choose(card).is_some(), eligible);
    let beast = object_in(&restored, None, ZoneKind::Battlefield, BEAST);
    assert!(choice.choose(beast).is_none());
    restored
}

fn assert_retained(game: &MagicEngine, known: Option<&str>) {
    for viewer in [A, B] {
        let mut copy = root_with_graph(game, viewer, |graph| {
            assert!(!graph.pending);
            assert!(graph.stack.is_empty());
            assert!(graph.draw_cast_source.is_none());
            if let Some(top) = known.filter(|_| viewer == A) {
                let [card] = graph.visible_library.as_slice() else {
                    panic!("the inspecting player knows one position")
                };
                assert_eq!(card.owner, A);
                assert_eq!(card.depth, 0);
                assert_eq!(
                    card.definition,
                    game.card_pack().id_for_oracle(top).unwrap()
                );
            } else {
                assert!(graph.visible_library.is_empty());
            }
            let player = graph.players.iter().find(|p| p.id == A).unwrap();
            assert_eq!(player.turn_usage.spells_cast.get(), 0);
            assert_eq!(player.turn_usage.cards_drawn.get(), 0);
            assert_eq!(player.failed_draw_attempts, 0);
        })
        .unwrap();
        assert_eq!(
            region(&copy, A, ZoneKind::Library).len(),
            region(game, A, ZoneKind::Library).len()
        );
        let mut id = 200;
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

#[test]
fn inspection_decline_and_empty_library_end_without_a_cast_offer() {
    for top in [Some(RAIN), None] {
        let mut game = upkeep(top.as_slice(), true);
        look_wait(&mut game);
        let mut copy = private_root(&game, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.pending_value_choice.is_some());
            assert!(graph.draw_cast_source.is_none());
        });
        assert!(matches!(
            inspect(&mut copy, top.is_none()),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            region(&copy, A, ZoneKind::Library).len(),
            usize::from(top.is_some())
        );
        assert_retained(&copy, None);
    }
}

#[test]
fn private_offer_can_close_with_or_without_a_legal_spell() {
    for (top, land, eligible) in [
        (RAIN, true, true),
        (BEARS, true, false),
        (RAIN, false, false),
    ] {
        let mut game = upkeep(&[top], land);
        look_wait(&mut game);
        assert!(matches!(
            inspect(&mut game, true),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        let mut copy = looked_at(&game, top, eligible);
        let forged = root_with_graph(&game, A, |graph| {
            graph.pending_object_choice.as_mut().unwrap().inspected[0].depth = Some(1);
        });
        assert!(forged.is_err());
        let choice = copy.pending_object_choice_decision().unwrap();
        let mut id = copy.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut copy, &mut id, A, &choice.cancel()),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(region(&copy, A, ZoneKind::Library).len(), 1);
        assert_retained(&copy, Some(top));
    }
}

fn announce(game: &mut MagicEngine, spell: &str) {
    let choice = game.pending_object_choice_decision().unwrap();
    let top = object_in(game, Some(A), ZoneKind::Library, spell);
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &choice.choose(top).unwrap()),
        MagicOutcome::Suspended(_)
    ));
}

fn target(game: &mut MagicEngine, spell: &str) {
    let mut copy = private_root(game, |graph| {
        assert!(graph.pending_targets.is_some());
        let source = graph.draw_cast_source.as_ref().unwrap();
        assert_eq!(source.selected, Some(source.drawn[0]));
    });
    let pending = copy.pending_target_decision().unwrap();
    assert_eq!(pending.authority, A);
    let target = if spell == RAIN {
        assert!(pending.choose_single(Target::Player(B)).is_none());
        Target::Object(object_in(&copy, None, ZoneKind::Battlefield, FOREST))
    } else {
        Target::Player(B)
    };
    let command = pending.choose_single(target).unwrap();
    let mut id = copy.pending_command_id().unwrap().0;
    let outcome = issued(&mut copy, &mut id, A, &command);
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        copy = private_root(&copy, |graph| assert!(graph.pending_payment.is_some()));
        let payment = copy.pending_payment().unwrap();
        assert_eq!(payment.authority, A);
        assert!(payment.sources.is_empty());
        let command_id = copy.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(&mut copy, &payment, command_id),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    *game = copy;
}

fn resolve_spell(game: &MagicEngine, spell: &str) {
    for viewer in [A, B] {
        let mut copy = root_with_graph(game, viewer, |graph| {
            assert!(!graph.pending);
            assert_eq!(graph.stack.len(), 1);
            assert!(graph.draw_cast_source.is_none());
            let player = graph.players.iter().find(|p| p.id == A).unwrap();
            assert_eq!(player.turn_usage.spells_cast.get(), 1);
            assert_eq!(player.turn_usage.nonhand_spells_cast.get(), 1);
            assert_eq!(player.turn_usage.cards_drawn.get(), 0);
        })
        .unwrap();
        object_in(&copy, None, ZoneKind::Stack, spell);
        assert!(region(&copy, A, ZoneKind::Library).is_empty());
        let mut id = 300;
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
        object_in(&copy, Some(A), ZoneKind::Graveyard, spell);
        if spell == RAIN {
            object_in(&copy, Some(B), ZoneKind::Graveyard, FOREST);
        }
        root_with_graph(&copy, viewer, |graph| {
            assert!(graph.stack.is_empty());
            let opponent = graph.players.iter().find(|p| p.id == B).unwrap();
            assert_eq!(opponent.life.get(), if spell == SHOCK { 18 } else { 20 });
        })
        .unwrap();
    }
}

fn observer_wait(game: &MagicEngine) -> SemanticReferenceGraph {
    let mut wait = None;
    let result = root_with_graph(game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        wait = Some(graph.clone());
    });
    assert!(matches!(result, Err(SimulationError::IncompleteKnowledge)));
    wait.unwrap()
}

#[test]
fn hidden_order_and_cast_legality_do_not_change_the_observer_wait() {
    let mut legal = upkeep(&[BEARS, RAIN], true);
    let mut ineligible = upkeep(&[RAIN, BEARS], true);
    look_wait(&mut legal);
    look_wait(&mut ineligible);
    assert_eq!(observer_wait(&legal), observer_wait(&ineligible));
    for game in [&mut legal, &mut ineligible] {
        assert!(matches!(
            inspect(game, true),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
    }
    assert_eq!(observer_wait(&legal), observer_wait(&ineligible));
    looked_at(&legal, RAIN, true);
    looked_at(&ineligible, BEARS, false);
}

#[test]
fn both_recipients_continue_through_upkeep_cast_and_resolution() {
    for spell in [RAIN, SHOCK] {
        let game = upkeep(&[spell], true);
        for viewer in [A, B] {
            let mut start = root(&game, viewer).unwrap();
            look_wait(&mut start);
            let mut copy = private_root(&start, |graph| {
                assert!(graph.visible_library.is_empty());
                assert!(graph.pending_value_choice.is_some());
                assert!(graph.draw_cast_source.is_none());
            });
            assert!(matches!(
                inspect(&mut copy, true),
                MagicOutcome::SuspendedObjectChoice(_)
            ));
            let mut offer = looked_at(&copy, spell, true);
            announce(&mut offer, spell);
            target(&mut offer, spell);
            resolve_spell(&offer, spell);
        }
    }
}
