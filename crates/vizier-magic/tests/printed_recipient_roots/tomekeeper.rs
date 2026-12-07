//! Printed zero-or-one entry modes survive independent recipient reconstruction.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TOME: &str = "08a0e845-9ef9-4de1-b9fe-4530357346ca";
const TRIO: &str = "f6036065-7196-44d4-8a27-2199f0e1a03c";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("tomekeeper-sources.jsonl"));
    let mut rows = vec![
        (TOME, A, ZoneKind::Hand),
        (TOME, A, ZoneKind::Hand),
        (TRIO, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 9));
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([231; 16]),
        [231; 32],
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
    tap_mana(&mut game, &mut id, A, ISLAND, 9);
    (game, id)
}

fn announce_entry(game: &mut MagicEngine, id: &mut u64) {
    let tome = object_in(game, Some(A), ZoneKind::Hand, TOME);
    let out = submit(game, id, A, MagicCommand::CastSpell { object: tome });
    finish_payment(game, id, out);
    for _ in 0..8 {
        if game.pending_mode_decision().is_some() {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedModes(_)
            ),
            "waiting for entry modes: {out:?}"
        );
    }
    panic!("missing printed Tomekeeper modes");
}

fn choose_mode(game: &mut MagicEngine, id: &mut u64, mode: Option<u32>) {
    let choice = game
        .pending_mode_decision()
        .expect("printed entry mode choice");
    assert_eq!(choice.player, A);
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    let command = match mode {
        Some(mode) => choice.choose_modes(vec![ModeId(mode)]).unwrap(),
        None => choice.choose_none().expect("empty mode election"),
    };
    *id = game.pending_command_id().unwrap().0;
    let outcome = submit(game, id, A, command);
    if mode.is_some() {
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("target mode: {outcome:?}")
        };
        let trio = object_in(game, None, ZoneKind::Battlefield, TRIO);
        let command = targets
            .choose_single(Target::Object(trio))
            .expect("real creature target");
        *id = game.pending_command_id().unwrap().0;
        let out = submit(game, id, A, command);
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "lock printed target: {out:?}"
        );
    } else {
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "completed empty choice: {outcome:?}"
        );
    }
}

#[test]
fn printed_optional_modes_prepare_unprepare_and_decline_survive_both_roots() {
    let (mut game, mut id) = setup();
    announce_entry(&mut game, &mut id);
    view_roundtrip_and_root(&game, A, "tomekeeper", "prepare mode chooser");
    // Mode choices and their source are public. The opponent can reconstruct
    // the pending state, but the authority remains the trigger's controller.
    let mut observer = root(&game, B).expect("observer can reconstruct public entry modes");
    let observer_choice = observer.pending_mode_decision().unwrap();
    assert_eq!(observer_choice.player, A);
    assert_eq!(observer_choice.authority, A);
    let mut observer_id = observer.pending_command_id().unwrap().0;
    let before = observer.state().clone();
    let denied = submit(
        &mut observer,
        &mut observer_id,
        B,
        observer_choice.choose_none().unwrap(),
    );
    assert!(
        matches!(denied, MagicOutcome::Rejected(_)),
        "opponent cannot elect modes: {denied:?}"
    );
    assert_eq!(observer.state(), &before);
    let mut first = root(&game, A).expect("chooser can reconstruct entry");
    choose_mode(&mut first, &mut id, Some(1));
    for viewer in [A, B] {
        root(&first, viewer).expect("targeted trigger root");
    }
    resolve(&mut first, &mut id);
    let trio = object_in(&first, None, ZoneKind::Battlefield, TRIO);
    assert!(
        first.prepared_spell_copy(trio).is_some(),
        "printed prepare creates a castable spell copy"
    );
    for viewer in [A, B] {
        root(&first, viewer).expect("prepared state root");
    }

    announce_entry(&mut first, &mut id);
    view_roundtrip_and_root(&first, A, "tomekeeper", "second mode chooser");
    for mode in [None, Some(2)] {
        let mut selected = root(&first, A).expect("second chooser root");
        let mut branch_id = selected.pending_command_id().unwrap().0;
        choose_mode(&mut selected, &mut branch_id, mode);
        if mode.is_none() {
            let forged = root_with_graph(&selected, A, |graph| {
                let choices = graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .references
                    .choices
                    .as_mut()
                    .unwrap();
                assert!(choices.empty_modes_selected);
                choices.modes.push(ModeId(1));
            });
            assert!(
                forged.is_err(),
                "an empty election cannot also contain a mode"
            );
        }
        for viewer in [A, B] {
            let mut branch = root(&selected, viewer).expect("locked optional mode root");
            let mut branch_id = 3000;
            resolve(&mut branch, &mut branch_id);
            let trio = object_in(&branch, None, ZoneKind::Battlefield, TRIO);
            let copy = branch.prepared_spell_copy(trio);
            if mode.is_some() {
                assert!(copy.is_none(), "printed unprepare removes the linked spell");
            } else {
                let copy = copy.expect("declining modes retains the prepared spell");
                let out = submit(
                    &mut branch,
                    &mut branch_id,
                    A,
                    MagicCommand::CastSpell { object: copy },
                );
                finish_payment(&mut branch, &mut branch_id, out);
                assert!(
                    branch.prepared_spell_copy(trio).is_none(),
                    "casting the copy unprepares the source"
                );
            }
        }
    }
}
