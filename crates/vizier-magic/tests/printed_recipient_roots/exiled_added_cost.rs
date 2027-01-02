//! A card that a permission plays from exile for an added cost: the root of
//! its owner keeps the cost, and the card stays public to both players.
use crate::common::{pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELLBINDER: &str = "8c4d7cbc-9cfc-4f0a-8844-e458ab806056";
const VIPER: &str = "8957f7c2-040c-4048-9f21-efa7c97682b7";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

/// A's Spellbinder has exiled B's Viper, and B holds priority.
fn exiled() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("exiled_added_cost.jsonl"));
    let mut rows = vec![(SPELLBINDER, A, ZoneKind::Hand), (VIPER, B, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([82; 16]),
        [82; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, PLAINS, 3);
    let card = object_in(&game, Some(A), ZoneKind::Hand, SPELLBINDER);
    let cast = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: card },
    );
    assert!(matches!(cast, MagicOutcome::Committed(_)), "{cast:?}");
    let mut entered = pass(&mut game, &mut id);
    if matches!(entered, MagicOutcome::Committed(_)) {
        entered = pass(&mut game, &mut id);
    }
    let MagicOutcome::Suspended(choice) = entered else {
        panic!("the trigger names its opponent: {entered:?}")
    };
    let command = choice.choose_single(Target::Player(B)).unwrap();
    submit(&mut game, &mut id, A, command);
    resolve(&mut game, &mut id);
    let decision = game.pending_object_choice_decision().unwrap();
    let viper = object_in(&game, Some(B), ZoneKind::Hand, VIPER);
    let command = decision.choose(viper).unwrap();
    let mut answer = game.pending_command_id().unwrap().0;
    let moved = submit(&mut game, &mut answer, A, command);
    assert!(matches!(moved, MagicOutcome::Committed(_)), "{moved:?}");
    let mut id = answer;
    let passed = pass(&mut game, &mut id);
    assert!(matches!(passed, MagicOutcome::Committed(_)), "{passed:?}");
    (game, id)
}

#[test]
fn the_owner_pays_the_added_cost_in_the_game_and_in_the_root() {
    let (game, id) = exiled();
    let copy = root(&game, B).expect("owner root");
    for (mut engine, who) in [(game.clone(), "game"), (copy, "root")] {
        let mut id = id + 100;
        // The Viper costs two mana. The grant adds two.
        tap_mana(&mut engine, &mut id, B, FOREST, 2);
        let card = object_in(&engine, None, ZoneKind::Exile, VIPER);
        let mut short = engine.clone();
        let mut short_id = id;
        let refused = submit(
            &mut short,
            &mut short_id,
            B,
            MagicCommand::CastSpell { object: card },
        );
        assert!(
            !matches!(refused, MagicOutcome::Committed(_)),
            "{who}: {refused:?}"
        );
        tap_mana(&mut engine, &mut id, B, FOREST, 2);
        let cast = submit(
            &mut engine,
            &mut id,
            B,
            MagicCommand::CastSpell { object: card },
        );
        assert!(
            matches!(cast, MagicOutcome::Committed(_)),
            "{who}: {cast:?}"
        );
        for viewer in [A, B] {
            root(&engine, viewer).expect("root with the spell on the stack");
        }
    }
}

#[test]
fn the_other_player_sees_the_exiled_card_and_cannot_cast_it() {
    let (game, _) = exiled();
    let mut copy = root(&game, A).expect("root of the other player");
    let card = object_in(&copy, None, ZoneKind::Exile, VIPER);
    let mut id = 500;
    let refused = submit(
        &mut copy,
        &mut id,
        B,
        MagicCommand::CastSpell { object: card },
    );
    assert!(
        !matches!(refused, MagicOutcome::Committed(_)),
        "{refused:?}"
    );
}
