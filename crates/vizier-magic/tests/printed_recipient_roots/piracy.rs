//! A permission to tap an opposing land never transfers the permanent.
use crate::common::{
    advance_quietly, issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    ManaExpiry, ManaKind, ObjectReference, ObjectRole, PhaseKind, PriorityState, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PIRACY: &str = "131acf69-fa5c-4ce7-9e39-2677af4f8907";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const VALLEY: &str = "23bbd091-f6ff-4514-97aa-42c08164b4eb";
const VEIN: &str = "616d6013-24f4-4999-9bf3-5b0764e52fa6";
const TOMB: &str = "23467047-6dba-4498-b783-1ebc4f74b8c2";

fn game_with(permanents: &[(&str, PlayerId)]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("piracy.jsonl"));
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(ISLAND, A, ZoneKind::Battlefield),
        card(ISLAND, A, ZoneKind::Battlefield),
        card(PIRACY, A, ZoneKind::Hand),
        card(BEARS, A, ZoneKind::Hand),
    ];
    for &(oracle, owner) in permanents {
        cards.push(card(oracle, owner, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(card(ISLAND, player, ZoneKind::Library));
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([109; 16]),
        [109; 32],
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
    {
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Piracy", stage);
    }
}

fn tap(game: &MagicEngine, oracle: &str, ability_ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, oracle),
            ability_ordinal,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    }
}

fn refused(game: &mut MagicEngine, player: PlayerId, cmd: MagicCommand) {
    let before = game.state().canonical_hash();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(player, 7),
            player,
            &cmd,
        )
        .is_err()
    );
    let mut id = 80_000;
    assert!(matches!(
        submit(game, &mut id, player, cmd),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(before, game.state().canonical_hash());
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected payment for {oracle}: {outcome:?}");
    };
    both(game, "spell payment");
    committed(&issued_payment(game, &payment, ClientCommandId(*id)));
    *id += 1;
    both(game, "spell on the stack");
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    committed(&pass(game, id));
    both(game, "resolution");
}

fn tapped(game: &MagicEngine, oracle: &str, controller: PlayerId) {
    let source = object_in(game, None, ZoneKind::Battlefield, oracle);
    assert_eq!(game.object_owner(source), Some(controller));
    assert_eq!(
        game.current_characteristics(source).unwrap().controller,
        Some(controller)
    );
    let state = game.state().objects().get(source).unwrap();
    assert!(matches!(&state.role, ObjectRole::Permanent(p) if p.tapped));
}

fn pool(game: &MagicEngine, player: PlayerId) -> &[vizier_magic_wire::state::ManaUnit] {
    &game
        .state()
        .active_instance()
        .players
        .get(&player)
        .unwrap()
        .mana
}

#[test]
fn piracy_recipient_plans_spell_with_opposing_lands() {
    let (mut game, mut id) = game_with(&[(FOREST, B), (PLAINS, B), (RING, B)]);
    both(&game, "before");
    let before = tap(&game, FOREST, 0);
    refused(&mut game, A, before);
    cast(&mut game, &mut id, PIRACY);
    resolve(&mut game, &mut id);
    // Either player may activate this source. Its controller's mana has
    // no spending condition from the other player's permission.
    let mut ordinary = root(&game, B).unwrap();
    let mut next = 200;
    committed(&pass(&mut ordinary, &mut next));
    let own = tap(&ordinary, FOREST, 0);
    committed(&issued(&mut ordinary, &mut next, B, &own));
    assert!(pool(&ordinary, A).is_empty());
    assert!(!pool(&ordinary, B)[0].is_restricted());
    tapped(&ordinary, FOREST, B);
    both(&ordinary, "ordinary controller activation");

    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        let mut next = 300;
        let denied = tap(&independent, RING, 0);
        refused(&mut independent, A, denied);
        cast(&mut independent, &mut next, BEARS);
        tapped(&independent, FOREST, B);
        tapped(&independent, PLAINS, B);
        resolve(&mut independent, &mut next);
        let bear = object_in(&independent, None, ZoneKind::Battlefield, BEARS);
        assert_eq!(
            independent
                .current_characteristics(bear)
                .unwrap()
                .controller,
            Some(A)
        );
    }
}

#[test]
fn piracy_recipient_continues_paid_mana_ability() {
    let (mut game, mut id) = game_with(&[(VALLEY, B), (PLAINS, A)]);
    cast(&mut game, &mut id, PIRACY);
    resolve(&mut game, &mut id);
    let activation = tap(&game, VALLEY, 0);
    let outcome = issued(&mut game, &mut id, A, &activation);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    both(&game, "mana ability payment");
    let mut restored = root(&game, A).unwrap();
    let pending = restored.pending_payment().unwrap();
    let pending_id = restored.pending_command_id().unwrap();
    assert_eq!(pending.player, A);
    assert_eq!(pending.sources.len(), 1);
    assert_eq!(
        pending.sources[0].source,
        object_in(&restored, None, ZoneKind::Battlefield, PLAINS)
    );
    committed(&issued_payment(&mut restored, &pending, pending_id));
    both(&restored, "mana ability committed");
    for viewer in [A, B] {
        let mut copy = root(&restored, viewer).unwrap();
        tapped(&copy, VALLEY, B);
        tapped(&copy, PLAINS, A);
        let source = object_in(&copy, None, ZoneKind::Battlefield, VALLEY);
        assert!(pool(&copy, B).is_empty());
        let units = pool(&copy, A);
        assert_eq!(units.len(), 2);
        for kind in [ManaKind::Green, ManaKind::Red] {
            assert!(units.iter().any(|unit| unit.kind == kind
                && unit.amount.get() == 1
                && unit.expires == ManaExpiry::Step
                && unit.source == ObjectReference::Live(source)
                && unit.is_restricted()));
        }
        let mut next = 400;
        cast(&mut copy, &mut next, BEARS);
        assert!(pool(&copy, A).is_empty());
        resolve(&mut copy, &mut next);
    }
}

#[test]
fn piracy_response_tap_and_activation_costs_keep_their_players() {
    let (mut game, mut id) = game_with(&[(MOUNTAIN, B), (VEIN, B), (TOMB, B)]);
    cast(&mut game, &mut id, PIRACY);
    committed(&pass(&mut game, &mut id));
    let response = tap(&game, MOUNTAIN, 0);
    committed(&issued(&mut game, &mut id, B, &response));
    both(&game, "response");
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert_eq!(pool(&copy, B).len(), 1);
        assert!(!pool(&copy, B)[0].is_restricted());
        let already_tapped = tap(&copy, MOUNTAIN, 0);
        refused(&mut copy, A, already_tapped);
        let sacrifice = tap(&copy, VEIN, 1);
        refused(&mut copy, A, sacrifice);
        let tomb = tap(&copy, TOMB, 0);
        let mut next = 500;
        committed(&issued(&mut copy, &mut next, A, &tomb));
        tapped(&copy, TOMB, B);
        assert_eq!(pool(&copy, A)[0].amount.get(), 2);
        assert!(pool(&copy, A)[0].is_restricted());
        let players = &copy.state().active_instance().players;
        assert_eq!(players.get(&A).unwrap().life.get(), 18);
        assert_eq!(players.get(&B).unwrap().life.get(), 20);
        both(&copy, "activator damage");
    }
}

#[test]
fn piracy_step_clears_mana_but_cleanup_expires_permission() {
    let (mut game, mut id) = game_with(&[(MOUNTAIN, B), (FOREST, B), (PLAINS, B)]);
    cast(&mut game, &mut id, PIRACY);
    resolve(&mut game, &mut id);
    let first = tap(&game, MOUNTAIN, 0);
    committed(&issued(&mut game, &mut id, A, &first));
    assert!(pool(&game, A)[0].is_restricted());
    committed(&pass(&mut game, &mut id));
    committed(&pass(&mut game, &mut id));
    both(&game, "next step");
    assert!(pool(&game, A).is_empty());
    let second = tap(&game, FOREST, 0);
    committed(&issued(&mut game, &mut id, A, &second));
    for _ in 0..40 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.normal_turn_player == B
            && matches!(flow.priority, PriorityState::Window { holder: A, .. })
        {
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).unwrap();
                assert!(pool(&copy, A).is_empty());
                let expired = tap(&copy, PLAINS, 0);
                refused(&mut copy, A, expired);
            }
            return;
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    panic!("expected A to receive priority on B's turn");
}
