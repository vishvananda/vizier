//! Printed Mr. House: compare each seeded roll to its own resulting tokens.
use crate::common::{finish_payment, issued, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{MagicEventKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOUSE: &str = "d4e54b48-956f-4467-8485-a5fdb44779fd";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = include_str!("mr-house-sources.jsonl");

fn tokens(game: &MagicEngine, subtype: &str) -> usize {
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
        .iter().filter(|id| {
            let row = flow.objects().find(|(object, _)| object == *id).unwrap().1;
            row.is_token()
                && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)
                && game.current_characteristics(**id).unwrap().type_line.subtypes.contains(&subtype)
        }).count()
}

#[test]
fn printed_house_roll_thresholds_follow_each_public_seeded_result() {
    let pack = wire_pack(SOURCE);
    let mut seen = [false; 3];
    for seed in 0..64_u8 {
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
            MatchId([1; 16]),
            [seed; 32],
            pack.clone(),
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
        let before = game.batches().len();
        resolve(&mut game, &mut id);
        let rolls = game.batches()[before..]
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| match &event.kind {
                MagicEventKind::RandomOutcome(outcome) if outcome.draw.domain == 6 => {
                    Some(outcome.draw.result + 1)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rolls.len(), 1, "one six-sided die without Treasure mana");
        let value = rolls[0];
        assert!((1..=6).contains(&value));
        let category = if value < 4 {
            0
        } else if value < 6 {
            1
        } else {
            2
        };
        seen[category] = true;
        assert_eq!(tokens(&game, "Robot"), 0);
        assert_eq!(tokens(&game, "Treasure"), 0);
        if value >= 4 {
            for viewer in [A, B] {
                let mut branch = root(&game, viewer).expect("pending trigger recipient root");
                let mut branch_id = 1000;
                resolve(&mut branch, &mut branch_id);
                assert_eq!(tokens(&branch, "Robot"), 1);
                assert_eq!(tokens(&branch, "Treasure"), usize::from(value >= 6));
            }
            resolve(&mut game, &mut id);
        }
        assert_eq!(tokens(&game, "Robot"), usize::from(value >= 4));
        assert_eq!(tokens(&game, "Treasure"), usize::from(value >= 6));
    }
    assert_eq!(
        seen, [true; 3],
        "seeds must cover all three printed thresholds"
    );
}
