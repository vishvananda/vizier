//! Garnet's attack choice and counter receipt survive a recipient root.
use crate::common::{finish_payment, issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const SOURCE: &str = include_str!("garnet-alexandria-sources.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const GARNET: &str = "8c709873-84b5-46c2-bb29-85b041a6df88";
const BENALIA: &str = "c15bb7eb-aaaa-4468-9641-8f706d6137e8";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn size(engine: &MagicEngine) -> (i64, i64) {
    let garnet = object_in(engine, None, ZoneKind::Battlefield, GARNET);
    let value = engine.current_characteristics(garnet).unwrap();
    (value.power.unwrap().get(), value.toughness.unwrap().get())
}

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (GARNET, A, ZoneKind::Battlefield),
        (BENALIA, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 8));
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
    let engine = MagicEngine::new_puzzle(
        MatchId([87; 16]),
        [87; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, 1)
}

#[test]
fn garnet_attack_saga_choice_survives_recipient_root() {
    let (mut engine, mut id) = setup();
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "garnet", "initial");
    }
    // Advance to the first main phase, then cast the Saga to add its first lore counter.
    for _ in 0..40 {
        let ctx = engine.state().active_flow_context().unwrap();
        let turn = &ctx.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut engine, &mut id, A, PLAINS, 3);
    let object = object_in(&engine, Some(A), ZoneKind::Hand, BENALIA);
    let cast = issued(&mut engine, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut engine, &mut id, cast);
    resolve(&mut engine, &mut id);
    // Chapter I creates a Knight, with no target or additional choice.
    resolve(&mut engine, &mut id);
    for _ in 0..20 {
        let ctx = engine.state().active_flow_context().unwrap();
        let turn = &ctx.flow().turn;
        if turn.step == Some(StepKind::DeclareAttackers) {
            break;
        }
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let garnet = object_in(&engine, None, ZoneKind::Battlefield, GARNET);
    let outcome = issued(
        &mut engine,
        &mut id,
        A,
        &MagicCommand::DeclareAttackers {
            attacker_defenders: vec![],
            attackers: vec![garnet],
            defender: B,
            bands: vec![],
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "attack: {outcome:?}"
    );
    assert_eq!(size(&engine), (2, 2));
    // Resolve the attack trigger until its any-number Saga selection suspends.
    for _ in 0..4 {
        if engine.pending_object_group_decision().is_some() {
            break;
        }
        let outcome = pass(&mut engine, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "trigger: {outcome:?}"
        );
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "garnet", "choice");
    }
    let live = engine.pending_object_group_decision().expect("Saga choice");
    assert_eq!(live.authority, A);
    let saga = object_in(&engine, None, ZoneKind::Battlefield, BENALIA);
    assert!(live.choose(vec![]).is_some());
    let live_choice = live.choose(vec![saga]).expect("select friendly Saga");
    let mut copy = root(&engine, A).expect("chooser's independent root");
    let selected = object_in(&copy, None, ZoneKind::Battlefield, BENALIA);
    let pending = copy
        .pending_object_group_decision()
        .expect("root Saga choice");
    assert_eq!(pending.authority, A);
    let choice = pending
        .choose(vec![selected])
        .expect("root can select Saga");
    let mut root_id = copy.pending_command_id().unwrap().0;
    let outcome = issued(&mut copy, &mut root_id, A, &choice);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "root choice: {outcome:?}"
    );
    assert_eq!(size(&copy), (3, 3));
    assert_eq!(size(&engine), (2, 2), "root is independent");
    let outcome = issued(&mut engine, &mut id, A, &live_choice);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "live choice: {outcome:?}"
    );
    assert_eq!(size(&engine), (3, 3));
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "garnet", "resolved");
        assert_eq!(size(&root(&engine, viewer).expect("resolved root")), (3, 3));
    }
}
