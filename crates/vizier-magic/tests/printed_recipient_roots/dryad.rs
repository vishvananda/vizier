//! Printed Dryad replacement follows the live source through recipient roots.
use crate::common::{pass, region, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DRYAD: &str = "b8ca5877-ac9e-4b15-8c23-c70f61b01895";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("dryad-sources.jsonl"));
    let mut rows = vec![
        (DRYAD, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([176; 16]),
        [176; 32],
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
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

#[test]
fn printed_dryad_live_replacement_and_departure_survive_both_recipient_roots() {
    let game = fixture();
    for viewer in [A, B] {
        let mut live = root(&game, viewer).expect("initial recipient root");
        let mut id = 1000;
        tap_mana(&mut live, &mut id, A, MOUNTAIN, 1);
        let bear = object_in(&live, None, ZoneKind::Battlefield, BEAR);
        cast_target(&mut live, &mut id, A, SHOCK, bear);
        for recipient in [A, B] {
            let mut pending = root(&live, recipient).expect("root with paid instant on stack");
            let mut pending_id = 2000;
            resolve(&mut pending, &mut pending_id);
            object_in(&pending, None, ZoneKind::Exile, SHOCK);
            object_in(&pending, Some(B), ZoneKind::Graveyard, BEAR);
            object_in(&pending, None, ZoneKind::Battlefield, DRYAD);
            assert!(region(&pending, A, ZoneKind::Graveyard).is_empty());
        }

        let mut departed = root(&game, viewer).expect("departure control root");
        let mut id = 3000;
        tap_mana(&mut departed, &mut id, A, MOUNTAIN, 1);
        let dryad = object_in(&departed, None, ZoneKind::Battlefield, DRYAD);
        cast_target(&mut departed, &mut id, A, SHOCK, dryad);
        resolve(&mut departed, &mut id);
        object_in(&departed, None, ZoneKind::Exile, SHOCK);
        object_in(&departed, Some(B), ZoneKind::Graveyard, DRYAD);
        for recipient in [A, B] {
            let mut resumed = root(&departed, recipient).expect("root after source departure");
            let mut resumed_id = 4000;
            tap_mana(&mut resumed, &mut resumed_id, A, MOUNTAIN, 1);
            let bear = object_in(&resumed, None, ZoneKind::Battlefield, BEAR);
            cast_target(&mut resumed, &mut resumed_id, A, SHOCK, bear);
            resolve(&mut resumed, &mut resumed_id);
            object_in(&resumed, Some(A), ZoneKind::Graveyard, SHOCK);
            object_in(&resumed, Some(B), ZoneKind::Graveyard, BEAR);
        }
    }
}
