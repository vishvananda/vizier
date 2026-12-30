//! Retribution's controller-of-target choice in serialized recipient roots.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RETRIBUTION: &str = "2c7b0034-7eb5-4950-b6dc-8e1d07d26899";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const HATCHLING: &str = "17b1094f-be67-465c-a91e-4010113bb352";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
// The HML source is absent from the checked candidate set. This is the
// assigned printed-source record, with its original-set provenance retained.
const RETRIBUTION_SOURCE: &str = r#"{"id":"55bacf5b-70d4-45bc-a7e2-44492fa182bc","oracle_id":"2c7b0034-7eb5-4950-b6dc-8e1d07d26899","name":"Retribution","original_set_codes":["HML"],"layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Choose two target creatures controlled by the same opponent. That player chooses and sacrifices one of those creatures. Put a -1/-1 counter on the other.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["R"],"color_identity":["R"],"color_indicator":null,"games":["mtgo"],"set":"me2","collector_number":"148","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn pending() -> MagicEngine {
    let supporting = include_str!("hellkite_hatchling_sources.jsonl")
        .lines()
        .filter(|line| {
            [BEAR, HATCHLING, MOUNTAIN]
                .iter()
                .any(|id| line.contains(id))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = wire_pack(&format!("{RETRIBUTION_SOURCE}\n{supporting}\n"));
    let mut rows = vec![
        (RETRIBUTION, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (HATCHLING, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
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
        MatchId([170; 16]),
        [170; 32],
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
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 4);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, RETRIBUTION);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target choice")
    };
    let targets = [BEAR, HATCHLING]
        .map(|oracle| Target::Object(object_in(&game, None, ZoneKind::Battlefield, oracle)));
    let command = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: targets.to_vec(),
            divisions: Vec::new(),
        }],
    };
    let outcome = submit(&mut game, &mut id, A, command);
    finish_payment(&mut game, &mut id, outcome);
    for _ in 0..4 {
        if game.pending_object_group_decision().is_some() {
            return game;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "resolution: {outcome:?}"
        );
    }
    panic!("controller's object selection was not offered")
}

fn final_state(game: &MagicEngine, sacrificed: &str, survivor: &str) {
    object_in(game, Some(B), ZoneKind::Graveyard, sacrificed);
    let object = object_in(game, None, ZoneKind::Battlefield, survivor);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    assert_eq!(state.counters.len(), 1);
    assert_eq!(state.counters[&CounterKindId(6)].get(), 1);
    let characteristics = game.current_characteristics(object).unwrap();
    assert_eq!(
        (
            characteristics.power.unwrap().get(),
            characteristics.toughness.unwrap().get()
        ),
        (1, 1)
    );
}

#[test]
fn printed_retribution_controller_selects_sacrifice_in_recipient_roots() {
    let game = pending();
    let live = game.pending_object_group_decision().unwrap();
    assert_eq!((live.player, live.authority), (B, B));
    assert_eq!((live.minimum, live.maximum), (1, 1));
    assert_eq!(live.candidates.len(), 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Retribution", "opponent selects a creature");
    }
    // Only B receives a continuation for this decision. The caster must
    // not be able to supply the opponent's answer (rule 608.2d).
    assert!(matches!(
        root(&game, A),
        Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
    ));
    let shortened = crate::knight::root_with_graph(&game, B, |graph| {
        let selection = graph
            .pending_object_group
            .as_mut()
            .expect("opponent's choice");
        assert_eq!(selection.candidates.len(), 2);
        selection.candidates.truncate(1);
    });
    assert!(matches!(
        shortened,
        Err(vizier_magic_wire::SimulationError::InvalidObservation)
    ));
    for (sacrificed, survivor) in [(BEAR, HATCHLING), (HATCHLING, BEAR)] {
        let mut copy = root(&game, B).expect("opponent's pending independent root");
        let choice = copy
            .pending_object_group_decision()
            .expect("restored selection");
        assert_eq!((choice.player, choice.authority), (B, B));
        assert_eq!(
            (choice.minimum, choice.maximum, choice.candidates.len()),
            (1, 1, 2)
        );
        let object = object_in(&copy, None, ZoneKind::Battlefield, sacrificed);
        assert!(choice.candidates.contains(&object));
        let command = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![object],
        };
        let mut id = copy.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut copy, &mut id, B, &command),
            MagicOutcome::Committed(_)
        ));
        final_state(&copy, sacrificed, survivor);
        for final_viewer in [A, B] {
            let final_root = root(&copy, final_viewer).expect("final serialized independent root");
            final_state(&final_root, sacrificed, survivor);
        }
    }
}
