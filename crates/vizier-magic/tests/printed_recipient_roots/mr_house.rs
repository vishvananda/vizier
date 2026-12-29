//! Mr. House's printed activation at both recipient boundaries.
use crate::common::{finish_payment, issued, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOUSE: &str = "d4e54b48-956f-4467-8485-a5fdb44779fd";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = include_str!("mr-house-sources.jsonl");

#[test]
fn printed_house_paid_roll_continues_from_both_recipient_roots() {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(HOUSE, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([73; 16]),
        [73; 32],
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
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 4);
    let house = object_in(&game, None, ZoneKind::Battlefield, HOUSE);
    let action = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: house,
            ability_ordinal: 1,
        },
    };
    let outcome = issued(&mut game, &mut id, A, &action);
    finish_payment(&mut game, &mut id, outcome);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("decoded recipient activation root");
        let house = object_in(&branch, None, ZoneKind::Battlefield, HOUSE);
        let flow = branch.state().active_flow_context().unwrap();
        let state = flow.objects().find(|(id, _)| *id == house).unwrap().1;
        assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        let mut branch_id = 1000;
        resolve(&mut branch, &mut branch_id);
        object_in(&branch, None, ZoneKind::Battlefield, HOUSE);
        for recipient in [A, B] {
            root(&branch, recipient).expect("recipient after the seeded roll");
        }
    }
}
