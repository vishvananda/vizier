//! Treasure mana spent on Mr. House changes the number of actual dice rolled.
use crate::common::{finish_payment, issued, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{MagicEventKind, ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOUSE: &str = "d4e54b48-956f-4467-8485-a5fdb44779fd";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const STRIKE: &str = "c34c17c7-3827-49a2-be25-67f44fdfe150";
const SOURCE: &str = include_str!("mr-house-treasure-sources.jsonl");

fn treasures(game: &MagicEngine) -> Vec<ObjectId> {
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Treasure")
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
        .iter().copied().filter(|id| {
            let row = flow.objects().find(|(object, _)| object == id).unwrap().1;
            row.is_token()
                && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)
                && game.current_characteristics(*id).unwrap().type_line.subtypes.contains(&subtype)
        }).collect()
}

fn resolve_roll(game: &mut MagicEngine, id: &mut u64, count: usize) {
    let before = game.batches().len();
    resolve(game, id);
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
    assert_eq!(rolls.len(), count, "one die plus each spent Treasure mana");
    assert!(rolls.iter().all(|face| (1..=6).contains(face)));
}

#[test]
fn printed_house_rolls_once_more_per_actual_treasure_mana_in_both_roots() {
    let pack = wire_pack(SOURCE);
    for treasure_count in 0..=2_usize {
        let mut rows = vec![(HOUSE, A, ZoneKind::Battlefield)];
        rows.extend(std::iter::repeat_n(
            (STRIKE, A, ZoneKind::Hand),
            treasure_count,
        ));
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
            MatchId([91; 16]),
            [91; 32],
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
        for created in 0..treasure_count {
            tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
            let spell = object_in(&game, Some(A), ZoneKind::Hand, STRIKE);
            let outcome = issued(
                &mut game,
                &mut id,
                A,
                &MagicCommand::CastSpell { object: spell },
            );
            finish_payment(&mut game, &mut id, outcome);
            resolve(&mut game, &mut id);
            assert_eq!(treasures(&game).len(), created + 1);
        }
        for treasure in treasures(&game) {
            let action = MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: treasure,
                    ability_ordinal: 0,
                    mana_kind: Some(ManaKind::Red.into()),
                    counters_removed: None,
                    sacrifice: None,
                },
            };
            assert!(matches!(
                issued(&mut game, &mut id, A, &action),
                MagicOutcome::Committed(_)
            ));
        }
        assert!(
            treasures(&game).is_empty(),
            "each actual Treasure was sacrificed for mana"
        );
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 4 - treasure_count);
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
            let mut branch = root(&game, viewer).expect("paid activation recipient root");
            let mut branch_id = 1000;
            resolve_roll(&mut branch, &mut branch_id, 1 + treasure_count);
        }
        resolve_roll(&mut game, &mut id, 1 + treasure_count);
    }
}
