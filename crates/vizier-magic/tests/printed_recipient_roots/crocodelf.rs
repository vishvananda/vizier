//! Recipient roots preserve a printed blue-paid hybrid Disguise special action.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CROCODELF: &str = "3ba223b7-743f-4f99-836e-869778fb2e99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCE: &str = include_str!("crocodelf-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(CROCODELF, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 8));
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
        MatchId([118; 16]),
        [118; 32],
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
    (game, id)
}

fn disguise_ordinal(game: &MagicEngine) -> u32 {
    let id = game.card_pack().id_for_oracle(CROCODELF).unwrap();
    let mechanic = game
        .card_pack()
        .catalog()
        .registries
        .mechanics
        .id_for("disguise")
        .unwrap();
    game.card_pack()
        .abilities(id)
        .into_iter()
        .find(|ability| ability.mechanic == mechanic)
        .expect("printed disguise")
        .ordinal
}

fn use_disguise(game: &mut MagicEngine, id: &mut u64, object: vizier_core::ObjectId) {
    let ordinal = disguise_ordinal(game);
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        },
    );
    finish_payment(game, id, outcome);
}

#[test]
fn blue_hybrid_disguise_roundtrips_and_turns_up_from_independent_roots() {
    let (mut game, mut id) = fixture();
    tap_mana(&mut game, &mut id, A, ISLAND, 8);
    let hand = object_in(&game, Some(A), ZoneKind::Hand, CROCODELF);
    use_disguise(&mut game, &mut id, hand);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let reconstructed = root(&game, viewer).expect("face-down root");
        let creature = object_in(&reconstructed, None, ZoneKind::Battlefield, CROCODELF);
        let current = reconstructed.current_characteristics(creature).unwrap();
        assert_eq!(current.power.unwrap().get(), 2);
        assert_eq!(current.toughness.unwrap().get(), 2);
    }
    let mut independent = root(&game, A).expect("payer independent root");
    let mut branch_id = 1000;
    let creature = object_in(&independent, None, ZoneKind::Battlefield, CROCODELF);
    use_disguise(&mut independent, &mut branch_id, creature);
    let shown = independent.current_characteristics(creature).unwrap();
    assert_eq!(shown.power.unwrap().get(), 5);
    assert_eq!(shown.toughness.unwrap().get(), 5);
    let live = object_in(&game, None, ZoneKind::Battlefield, CROCODELF);
    assert_eq!(
        game.current_characteristics(live)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    use_disguise(&mut game, &mut id, live);
    for viewer in [A, B] {
        let reconstructed = root(&game, viewer).expect("face-up root");
        let creature = object_in(&reconstructed, None, ZoneKind::Battlefield, CROCODELF);
        let current = reconstructed.current_characteristics(creature).unwrap();
        assert_eq!(current.power.unwrap().get(), 5);
        assert_eq!(current.toughness.unwrap().get(), 5);
    }
}
