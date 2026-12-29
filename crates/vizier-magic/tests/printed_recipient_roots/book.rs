//! Book Burning's printed APNAP offers across serialized recipient roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BOOK: &str = "644a8946-4890-4c2b-978f-02eedc95b5ad";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn pending() -> MagicEngine {
    let pack = wire_pack(include_str!("book-sources.jsonl"));
    let mut rows = vec![
        (BOOK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 8));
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([181; 16]),
        [181; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    let book = object_in(&game, Some(A), ZoneKind::Hand, BOOK);
    let MagicOutcome::Suspended(target) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: book },
    ) else {
        panic!("target player")
    };
    let result = submit(
        &mut game,
        &mut id,
        A,
        target.choose_single(Target::Player(B)).unwrap(),
    );
    finish_payment(&mut game, &mut id, result);
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            return game;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("missing first printed choice")
}

fn choose(game: &mut MagicEngine, player: PlayerId, answer: bool) {
    let choice = game.pending_value_decision().expect("printed choice");
    assert_eq!(choice.authority, player);
    let mut id = game.pending_command_id().unwrap().0;
    let result = submit(
        game,
        &mut id,
        player,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(answer),
        },
    );
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{result:?}"
    );
}

#[test]
fn printed_book_burning_choices_continue_from_serialized_roots() {
    for (first, second) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut native = pending();
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "Book Burning", "first choice");
        }
        let mut first_root = root(&native, A).expect("first chooser root");
        let initial = first_root.pending_value_decision().unwrap();
        let stale = MagicCommand::ChooseValue {
            decision_id: initial.id,
            decision_revision: initial.expected_revision,
            value: DecisionValue::Bool(first),
        };
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let offered = first_root
            .player_view_action_for_command(&mut projection, A, &stale)
            .expect("first chooser's issued decision");
        let offered = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&offered),
        )
        .unwrap();
        let id = first_root.pending_command_id().unwrap();
        assert!(
            first_root
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &offered,
                    ActorId(102),
                    id,
                )
                .is_err(),
            "the other recipient cannot submit A's choice"
        );
        let (meta, bound) = first_root
            .player_view_dispatch(&mut projection, &offered, ActorId(101), id)
            .expect("first chooser dispatch");
        assert_eq!(bound, stale);
        choose(&mut native, A, first);
        let result = first_root.submit(meta, bound);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{result:?}"
        );
        assert_eq!(first_root.pending_value_decision().unwrap().authority, B);
        let revision = first_root.state().revision();
        let replay = first_root.submit(meta, stale.clone());
        assert!(
            matches!(replay, MagicOutcome::SuspendedValueChoice(_)),
            "an exact retry replays the stored outcome: {replay:?}"
        );
        assert_eq!(
            first_root.state().revision(),
            revision,
            "retry must not mutate state"
        );
        assert_eq!(first_root.pending_value_decision().unwrap().authority, B);
        assert!(
            first_root
                .player_view_dispatch(
                    &mut projection,
                    &offered,
                    ActorId(101),
                    ClientCommandId(id.0 + 1)
                )
                .is_err(),
            "the consumed first-choice action must be stale"
        );
        assert_eq!(
            first_root.state().revision(),
            revision,
            "stale dispatch must not mutate state"
        );
        // Rule 101.4: all players choose before these actions happen together.
        assert_eq!(native.state().root_instance().players[&A].life.get(), 20);
        assert_eq!(
            first_root.state().root_instance().players[&A].life.get(),
            20
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(&first_root, viewer, "Book Burning", "second choice");
        }
        let mut second_root = root(&first_root, B).expect("second chooser root");
        choose(&mut native, B, second);
        choose(&mut first_root, B, second);
        choose(&mut second_root, B, second);
        for game in [&native, &first_root, &second_root] {
            assert_eq!(
                game.state().root_instance().players[&A].life.get(),
                if first { 14 } else { 20 }
            );
            assert_eq!(
                game.state().root_instance().players[&B].life.get(),
                if second { 14 } else { 20 }
            );
            assert_eq!(
                region(game, B, ZoneKind::Library).len(),
                if first || second { 8 } else { 2 }
            );
            assert_eq!(
                region(game, B, ZoneKind::Graveyard).len(),
                if first || second { 0 } else { 6 }
            );
        }
    }
}
