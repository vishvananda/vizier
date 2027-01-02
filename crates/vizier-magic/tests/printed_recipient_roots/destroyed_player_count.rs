//! A search whose bound counts the players that lost a permanent: the root of
//! the searcher holds the count at the pause and ends as the game does.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{card_definition, object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ObjectRole;
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHAI: &str = "155ee70b-898c-472f-a5e7-71f14da94894";
const ANTHEM: &str = "e3886fe8-9b76-4613-8891-4ec74657c087";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const DESERT: &str = "195107ad-879d-4b02-a44a-a3ba70fedf88";

/// A searches after each player lost an Anthem.
fn searching() -> MagicEngine {
    let pack = wire_pack(include_str!("destroyed_player_count.jsonl"));
    let mut rows = vec![
        (SHAI, A, ZoneKind::Hand),
        (ANTHEM, A, ZoneKind::Battlefield),
        (ANTHEM, B, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Library),
        (DESERT, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 9));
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
        MatchId([83; 16]),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, FOREST, 9);
    let card = object_in(&game, Some(A), ZoneKind::Hand, SHAI);
    let cast = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: card },
    );
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..4 {
        if game.pending_object_group_decision().is_some() {
            break;
        }
        pass(&mut game, &mut id);
    }
    game
}

/// The objects of each zone that the search can change, by card and by
/// tapped state.
fn summary(engine: &MagicEngine) -> Vec<String> {
    let flow = engine.state().active_flow_context().unwrap();
    let mut rows = Vec::new();
    for (zone, player) in [
        (ZoneKind::Battlefield, None),
        (ZoneKind::Graveyard, Some(A)),
        (ZoneKind::Graveyard, Some(B)),
        (ZoneKind::Library, Some(A)),
    ] {
        let mut found = flow
            .objects_in(flow.location(zone, player).unwrap())
            .unwrap()
            .iter()
            .map(|object| {
                let tapped = flow.objects().any(|(id, state)| {
                    id == *object
                        && matches!(
                            &state.role,
                            ObjectRole::Permanent(permanent) if permanent.tapped
                        )
                });
                format!(
                    "{zone:?} {player:?} {:?} {tapped}",
                    card_definition(engine, *object)
                )
            })
            .collect::<Vec<_>>();
        found.sort();
        rows.extend(found);
    }
    rows
}

/// A takes the Forest and the Desert.
fn take_both(engine: &mut MagicEngine) {
    let decision = engine.pending_object_group_decision().expect("search");
    let forest = object_in(engine, Some(A), ZoneKind::Library, FOREST);
    let desert = object_in(engine, Some(A), ZoneKind::Library, DESERT);
    let command = decision.choose(vec![forest, desert]).unwrap();
    let mut id = engine.pending_command_id().unwrap().0;
    let found = submit(engine, &mut id, A, command);
    assert!(matches!(found, MagicOutcome::Committed(_)), "{found:?}");
}

#[test]
fn the_root_of_the_searcher_holds_the_count_of_players() {
    let mut game = searching();
    let total = game
        .pending_object_group_decision()
        .expect("search")
        .maximum;
    assert_eq!(total, 2);
    let mut owner = root(&game, A).expect("root of the searcher");
    // The other player does not know the cards that A chooses from, so no
    // root of that player starts at this pause.
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let decision = owner.pending_object_group_decision().expect("the pause");
    assert_eq!(decision.maximum, total);
    assert_eq!(decision.player, A);
    take_both(&mut game);
    take_both(&mut owner);
    assert_eq!(summary(&game), summary(&owner));
    // After the search each player has a root of the same board again.
    for viewer in [A, B] {
        root(&game, viewer).expect("root after the search");
    }
}
