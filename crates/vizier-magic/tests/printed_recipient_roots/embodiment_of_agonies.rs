//! Printed distinct graveyard mana costs through independent recipient play.
use crate::common::{issued, issued_payment, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, ObjectRole, PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const EMBODIMENT: &str = "9d6686a0-1648-42f6-a606-16d2a84138a7";
const ZOMBIE: &str = "49b2ac03-e989-45d9-813f-fddf18d632fc";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("embodiment_of_agonies_sources.jsonl"));
    let mut rows = vec![
        (EMBODIMENT, A, ZoneKind::Hand),
        (EMBODIMENT, A, ZoneKind::Graveyard), // {1}{B}{B}
        (ZOMBIE, A, ZoneKind::Graveyard),     // {2}{B}
        (ZOMBIE, A, ZoneKind::Graveyard),     // duplicate cost
        (SWAMP, A, ZoneKind::Graveyard),      // land is excluded
        (GIANT, B, ZoneKind::Graveyard),      // opponent is excluded
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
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
    MagicEngine::new_puzzle(
        MatchId([174; 16]),
        [174; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for player in [A, B] {
        view_roundtrip_and_root(game, player, "Embodiment of Agonies", stage);
    }
}

fn pass(game: &mut MagicEngine, id: &mut u64) {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority window")
    };
    let out = issued(game, id, holder, &MagicCommand::PassPriority);
    assert!(matches!(out, MagicOutcome::Committed(_)), "pass: {out:?}");
}

fn play(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..40 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        pass(game, id);
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase,
        PhaseKind::PrecombatMain
    );
    let definition = game.card_pack().id_for_oracle(SWAMP).unwrap();
    for _ in 0..3 {
        let flow = game.state().active_flow_context().unwrap();
        let source = flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
            .iter().copied().find(|object| flow.objects().any(|(id, state)| {
                id == *object && state.representation.card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
                    && matches!(&state.role, ObjectRole::Permanent(p) if p.base_controller == A && !p.tapped)
            })).unwrap();
        let out = issued(
            game,
            id,
            A,
            &MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        assert!(matches!(out, MagicOutcome::Committed(_)), "mana: {out:?}");
    }
    let card = object_in(game, Some(A), ZoneKind::Hand, EMBODIMENT);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: card });
    match out {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            views(game, "payment");
            let parent = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(game, &payment, parent),
                MagicOutcome::Committed(_)
            ));
            *id = parent.0 + 1;
        }
        other => panic!("cast: {other:?}"),
    }
    views(game, "on stack");
    pass(game, id);
    pass(game, id);
}

fn counters(game: &MagicEngine) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, EMBODIMENT);
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .counters
        .get(&CounterKindId(1))
        .map_or(0, |n| n.get())
}

#[test]
fn printed_embodiment_distinct_costs_survive_recipient_play() {
    let game = fixture();
    views(&game, "initial");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent initial recipient root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        play(&mut branch, &mut id);
        assert_eq!(
            counters(&branch),
            2,
            "two distinct costs, not mana values or card count"
        );
        views(&branch, "resolved");
        for observer in [A, B] {
            let resolved = root(&branch, observer).expect("independent resolved recipient root");
            assert_eq!(counters(&resolved), 2);
        }
    }
}
