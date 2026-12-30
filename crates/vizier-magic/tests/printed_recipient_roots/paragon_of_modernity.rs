//! Printed activation-payment colors across recipient roots and resolution.
use crate::common::{issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::AbilityActivation;
use vizier_magic_wire::state::{CounterKindId, ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PARAGON: &str = "c1c62704-1f20-48cf-8588-47e7fca85f7b";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const PLUS_ONE_PLUS_ONE: CounterKindId = CounterKindId(1);

fn fixture(three_colors: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("paragon-of-modernity-sources.jsonl"));
    let third = if three_colors { SWAMP } else { PLAINS };
    let mut rows = vec![
        (PARAGON, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (third, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Hand),
        (SWAMP, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([143; 16]),
        [143; 32],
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
    game
}

fn root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let own = if viewer == A { PLAINS } else { SWAMP };
    let definition = game.card_pack().id_for_oracle(own).unwrap();
    root_with_graph(game, viewer, |graph| {
        assert!(graph.visible_other_hands.is_empty());
        assert!(
            graph
                .recipient_hand
                .iter()
                .any(|card| card.definition == definition)
        );
    })
    .expect("independent recipient root")
}

fn assert_paragon(game: &MagicEngine, expected_pt: i64, expected_counters: i64) {
    let source = object_in(game, None, ZoneKind::Battlefield, PARAGON);
    let characteristics = game.current_characteristics(source).unwrap();
    assert_eq!(characteristics.power.unwrap().get(), expected_pt);
    assert_eq!(characteristics.toughness.unwrap().get(), expected_pt);
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == source).unwrap().1;
    assert_eq!(
        object
            .counters
            .get(&PLUS_ONE_PLUS_ONE)
            .map_or(0, |n| n.get()),
        expected_counters
    );
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, PARAGON);
    let definition = game.card_pack().id_for_oracle(PARAGON).unwrap();
    let abilities = game.card_pack().activated_ability_definitions(definition);
    assert_eq!(abilities.len(), 1);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: abilities[0].ordinal,
        },
    };
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let fence = game.player_view_fence();
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            ClientCommandId(*id),
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(*id),
        )
        .unwrap();
    assert_eq!(bound, command);
    let outcome = game.submit(meta, bound);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("activation must offer payment: {outcome:?}");
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "paragon-of-modernity", "activation-payment");
    }
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued_payment(game, &payment, ClientCommandId(*id)),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(*id),
        )
        .is_err()
    );
    assert_eq!(game.state(), &after);
    assert!(game.state().root_instance().players[&A].mana.is_empty());
}

fn resolve(game: &mut MagicEngine, id: &mut u64, three_colors: bool) {
    assert_paragon(game, 2, 0);
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_paragon(game, 3, i64::from(three_colors));
    for viewer in [A, B] {
        let copy = root(game, viewer);
        assert_paragon(&copy, 3, i64::from(three_colors));
    }
}

#[test]
fn paragon_of_modernity_activation_colors_survive_recipient_roots() {
    for three_colors in [true, false] {
        let initial = fixture(three_colors);
        for viewer in [A, B] {
            let mut game = root(&initial, viewer);
            let mut id = 1000 + u64::from(viewer.0) * 100;
            assert_paragon(&game, 2, 0);
            tap_mana(
                &mut game,
                &mut id,
                A,
                PLAINS,
                if three_colors { 1 } else { 2 },
            );
            tap_mana(&mut game, &mut id, A, ISLAND, 1);
            if three_colors {
                tap_mana(&mut game, &mut id, A, SWAMP, 1);
            }
            let mana = &game.state().root_instance().players[&A].mana;
            let count = |kind| {
                mana.iter()
                    .filter(|unit| unit.kind == kind)
                    .map(|unit| unit.amount.get())
                    .sum::<i64>()
            };
            assert_eq!(count(ManaKind::White), if three_colors { 1 } else { 2 });
            assert_eq!(count(ManaKind::Blue), 1);
            assert_eq!(count(ManaKind::Black), i64::from(three_colors));
            activate(&mut game, &mut id);
            assert_paragon(&game, 2, 0);
            for observer in [A, B] {
                let mut stack_root = root(&game, observer);
                let mut root_id = 2000 + u64::from(observer.0) * 100;
                resolve(&mut stack_root, &mut root_id, three_colors);
            }
            resolve(&mut game, &mut id, three_colors);
        }
    }
}
