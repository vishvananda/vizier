//! Printed Rhythm and Goblin supply separate Riot instances at one entry.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RHYTHM: &str = "acfa77fd-3610-4f12-9c3c-bd860ce91700";
const GOBLIN: &str = "1003304f-af01-4235-af82-6ef901bd00bf";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCES: &str = include_str!("rhythm-sources.jsonl");

fn entry_choice(rhythm_owner: PlayerId) -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (RHYTHM, rhythm_owner, ZoneKind::Battlefield),
        (GOBLIN, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([173; 16]),
        [173; 32],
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
    tap_mana(&mut game, &mut id, A, FOREST, 1);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let goblin = object_in(&game, Some(A), ZoneKind::Hand, GOBLIN);
    let cast = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: goblin },
    );
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..8 {
        if game.pending_variable_decision().is_some() {
            return game;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedVariables(_)
            ),
            "resolving Goblin: {outcome:?}"
        );
    }
    panic!("Goblin's Riot entry choice did not appear")
}

#[test]
fn printed_rhythm_and_goblin_rebuild_two_riot_choices_for_both_recipients() {
    let game = entry_choice(A);
    let choice = game
        .pending_variable_decision()
        .expect("Riot entry decision");
    assert_eq!(choice.player, A);
    assert_eq!(choice.authority, A);
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(choice.variables[0].minimum.get(), 0);
    assert_eq!(
        choice.variables[0].maximum.get(),
        2,
        "one printed plus one granted Riot"
    );
    assert_eq!(
        choice.spell,
        object_in(&game, None, ZoneKind::Stack, GOBLIN)
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "rhythm", "Riot entry choice");
    }
    let mut chooser = root(&game, A).expect("independent chooser root");
    let choice = chooser
        .pending_variable_decision()
        .expect("restored Riot choice");
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(choice.variables[0].maximum.get(), 2);
    let command = choice
        .choose(choice.variables[0].id, 2_i64.into())
        .expect("choose both counters");
    let mut command_id = chooser.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut chooser, &mut command_id, A, command),
        MagicOutcome::Committed(_)
    ));

    for viewer in [A, B] {
        view_roundtrip_and_root(&chooser, viewer, "rhythm", "both counters entered");
        let resolved = root(&chooser, viewer).expect("independent public resolved root");
        let goblin = object_in(&resolved, None, ZoneKind::Battlefield, GOBLIN);
        let flow = resolved.state().active_flow_context().unwrap();
        let object = flow.objects().find(|(id, _)| *id == goblin).unwrap().1;
        assert_eq!(
            object
                .counters
                .values()
                .map(|value| value.get())
                .sum::<i64>(),
            2
        );
        let current = resolved.current_characteristics(goblin).unwrap();
        assert_eq!(current.power.unwrap().get(), 4);
        assert_eq!(current.toughness.unwrap().get(), 4);
        let haste = resolved
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        assert!(
            !current.keywords.contains(&haste),
            "both Riot instances chose counters"
        );
    }

    let opposing_rhythm = entry_choice(B);
    let choice = opposing_rhythm
        .pending_variable_decision()
        .expect("intrinsic Riot");
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(
        choice.variables[0].maximum.get(),
        1,
        "opponent's Rhythm grants no Riot"
    );
}
