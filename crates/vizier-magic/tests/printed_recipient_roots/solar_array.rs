//! Solar Array's issued mana activation and the next artifact's sunburst.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ARRAY: &str = "e8e2f273-5e74-4f16-8d49-2e86e9c9f2dc";
const AUTOMATON: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(artifact: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("solar_array_sources.jsonl"));
    let mut rows = vec![
        (ARRAY, A, ZoneKind::Battlefield),
        (artifact, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([219; 16]),
        [219; 32],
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
    (game, id)
}

fn tap(game: &mut MagicEngine, id: &mut u64, oracle: &str, color: Option<ManaKind>) {
    let source = object_in(game, None, ZoneKind::Battlefield, oracle);
    let command = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: color.map(Into::into),
            counters_removed: None,
            sacrifice: None,
        },
    };
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn activate_array(game: &mut MagicEngine, id: &mut u64) {
    tap(game, id, ARRAY, Some(ManaKind::Green));
    let mana = &game.state().root_instance().players[&A].mana;
    assert_eq!(
        mana.iter()
            .filter(|unit| unit.kind == ManaKind::Green)
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        1
    );
}

fn cast_and_resolve(game: &mut MagicEngine, id: &mut u64, artifact: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, artifact);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            issued_payment(game, &payment, ClientCommandId(*id));
            *id += 1;
        }
        other => panic!("artifact cast/payment: {other:?}"),
    }
    // The next-cast trigger resolves before the artifact spell.
    resolve(game, id);
    resolve(game, id);
}

fn counters(game: &MagicEngine, artifact: &str, kind: CounterKind) -> Vec<i64> {
    let definition = game.card_pack().id_for_oracle(artifact).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .filter_map(|id| {
            let object = flow.objects().find(|(candidate, _)| candidate == id)?.1;
            let card = object.representation.card_like()?.card_definition()?;
            (card == definition).then(|| {
                object
                    .counters
                    .get(&vizier_magic_wire::counter_kind_id(kind))
                    .map_or(0, |number| number.get())
            })
        })
        .collect()
}

fn continuation(game: &mut MagicEngine, id: &mut u64, artifact: &str) {
    if artifact == ARRAY {
        tap(game, id, PLAINS, None);
        tap(game, id, ISLAND, None);
    }
    cast_and_resolve(game, id, artifact);
    if artifact == AUTOMATON {
        assert_eq!(counters(game, AUTOMATON, CounterKind::PlusOnePlusOne), [1]);
        assert_eq!(counters(game, AUTOMATON, CounterKind::Charge), [0]);
    } else {
        let mut counts = counters(game, ARRAY, CounterKind::Charge);
        counts.sort_unstable();
        assert_eq!(counts, [0, 3]);
        assert_eq!(counters(game, ARRAY, CounterKind::PlusOnePlusOne), [0, 0]);
    }
}

#[test]
fn printed_array_choice_and_artifact_sunburst_continue_from_both_roots() {
    for artifact in [AUTOMATON, ARRAY] {
        let (mut native, mut id) = fixture(artifact);
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "solar-array", "before-mana");
            let mut branch = root(&native, viewer).expect("independent initial root");
            let mut branch_id = 7000 + u64::from(viewer.0) * 100;
            activate_array(&mut branch, &mut branch_id);
            view_roundtrip_and_root(&branch, viewer, "solar-array", "after-mana");
            let mut resumed = root(&branch, viewer).expect("independent delayed-effect root");
            continuation(&mut resumed, &mut branch_id, artifact);
        }
        activate_array(&mut native, &mut id);
        continuation(&mut native, &mut id, artifact);
    }
}
