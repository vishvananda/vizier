//! CR 614.1c and 603.8 at a public entry decision and its continuation.
use super::common::{issued, issued_payment, pass, wire_pack};
use super::knight::{object_in, resolve, root, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LICH: &str = "520c4d88-34b6-4a26-81ca-65eb8b10461c";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const AXE: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn cast(artifacts: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("lich_entry.jsonl"));
    let mut rows = vec![(LICH, A, ZoneKind::Hand), (AXE, B, ZoneKind::Battlefield)];
    rows.extend(artifacts.iter().map(|id| (*id, A, ZoneKind::Battlefield)));
    rows.extend([(SWAMP, A, ZoneKind::Battlefield); 3]);
    for player in [A, B] {
        rows.extend([(SWAMP, player, ZoneKind::Library); 4]);
    }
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
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 3);
    let object = object_in(&game, Some(A), ZoneKind::Hand, LICH);
    let command = MagicCommand::CastSpell { object };
    let outcome = issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(&mut game, &payment, ClientCommandId(id)),
            MagicOutcome::Committed(_)
        ));
        id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Stack, LICH);
    }
    (game, id)
}

fn counters(game: &MagicEngine, oracle: &str) -> i64 {
    let card = object_in(game, None, ZoneKind::Battlefield, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let (_, state) = flow.objects().find(|(id, _)| *id == card).unwrap();
    state
        .counters
        .get(&counter_kind_id(CounterKind::Phylactery))
        .map_or(0, |value| value.get())
}

fn answer(game: &mut MagicEngine, selected: u32) {
    let Some(MagicOutcome::SuspendedModes(choice)) = game.pending_entry_value_decision() else {
        panic!("entry question")
    };
    assert_eq!((choice.player, choice.authority), (A, A));
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(choice.modes, [ModeId(1), ModeId(2)]);
    assert!(choice.choose_none().is_none());
    assert!(choice.choose_modes(vec![ModeId(3)]).is_none());
    assert!(choice.choose_modes(choice.modes.clone()).is_none());
    assert_eq!(choice.spell, object_in(game, None, ZoneKind::Stack, LICH));
    for card in [MEMNITE, THOPTER, AXE] {
        assert_eq!(counters(game, card), 0);
    }
    let command = choice.choose_modes(vec![ModeId(selected)]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    object_in(game, None, ZoneKind::Battlefield, LICH);
    assert_eq!(counters(game, MEMNITE), i64::from(selected == 1));
    assert_eq!(counters(game, THOPTER), i64::from(selected == 2));
    assert_eq!(counters(game, AXE), 0);
}

#[test]
fn mandatory_counter_choice_survives_both_roots() {
    let (mut game, mut id) = cast(&[MEMNITE, THOPTER]);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::SuspendedModes(_)
    ));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("public entry continuation");
        answer(&mut copy, 1);
        let mut other = root(&game, viewer).unwrap();
        answer(&mut other, 2);
    }
    answer(&mut game, 2);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(counters(&copy, THOPTER), 1);
        object_in(&copy, None, ZoneKind::Battlefield, LICH);
    }
}

#[test]
fn no_controlled_artifact_leaves_a_sacrifice_trigger() {
    let (mut game, mut id) = cast(&[]);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Battlefield, LICH);
        assert_eq!(counters(&copy, AXE), 0);
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        object_in(&copy, Some(A), ZoneKind::Graveyard, LICH);
    }
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, LICH);
    }
}
