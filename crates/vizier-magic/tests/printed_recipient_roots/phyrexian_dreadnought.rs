//! Printed resolving sacrifice payment through recipient views and independent roots.
use crate::common::{issued, issued_payment, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DREAD: &str = "a7950edb-5670-46fd-a30e-0fe888a5a32b";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PRINTED: &str = r#"{"id":null,"oracle_id":"a7950edb-5670-46fd-a30e-0fe888a5a32b","name":"Phyrexian Dreadnought","original_set_codes":["MIR"],"layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Phyrexian Dreadnought","oracle_text":"Trample\nWhen this creature enters, sacrifice it unless you sacrifice any number of creatures with total power 12 or greater.","power":"12","toughness":"12","loyalty":null,"defense":null,"keywords":["Trample"],"produced_mana":null,"colors":[],"color_identity":[],"color_indicator":null,"games":["paper"],"set":"MIR","collector_number":"315","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture() -> MagicEngine {
    let mut sources = vec![PRINTED.to_owned()];
    for (source, name) in [
        (include_str!("cry-sources.jsonl"), "Grizzly Bears"),
        (include_str!("rhythm-sources.jsonl"), "Forest"),
    ] {
        sources.extend(
            source
                .lines()
                .filter(|line| {
                    line.contains(&format!("\"name\":\"{name}\""))
                        || line.contains(&format!("\"name\": \"{name}\""))
                })
                .map(str::to_owned),
        );
    }
    let pack = wire_pack(&sources.join("\n"));
    let mut rows = vec![
        (DREAD, A, ZoneKind::Hand, 0),
        (BEAR, A, ZoneKind::Battlefield, 4),
        (BEAR, A, ZoneKind::Battlefield, 4),
        (BEAR, B, ZoneKind::Battlefield, 4),
        (FOREST, A, ZoneKind::Battlefield, 0),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([213; 16]),
        [213; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Phyrexian Dreadnought", stage);
    }
}

fn pass_issued(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority")
    };
    issued(game, id, holder, &MagicCommand::PassPriority)
}

fn enter(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PrecombatMain
        {
            break;
        }
        assert!(matches!(pass_issued(game, id), MagicOutcome::Committed(_)));
    }
    let card = object_in(game, Some(A), ZoneKind::Hand, DREAD);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object: card });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        views(game, "casting payment");
        let pending = game.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(game, &payment, pending),
            MagicOutcome::Committed(_)
        ));
        *id = pending.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    views(game, "spell on stack");
    for _ in 0..12 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let outcome = pass_issued(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "entry trigger: {outcome:?}"
        );
    }
    panic!("resolving sacrifice choice not offered");
}

fn command(game: &MagicEngine, objects: Vec<vizier_core::ObjectId>) -> MagicCommand {
    let choice = game.pending_object_group_decision().unwrap();
    MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects,
    }
}

#[test]
fn printed_dreadnought_optional_sacrifice_recipient_continuations() {
    let initial = fixture();
    views(&initial, "initial");
    for viewer in [A, B] {
        let mut live = root(&initial, viewer).expect("initial root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        enter(&mut live, &mut id);
        // This is a resolving selection. Only the chooser sees the
        // offered candidates. The opponent sees a concealed continuation.
        views(&live, "resolving sacrifice");
        let chooser = root(&live, A).expect("decision authority root");
        let choice = chooser.pending_object_group_decision().unwrap();
        assert_eq!(choice.player, A);
        assert_eq!(choice.authority, A);
        assert_eq!(
            choice.kind,
            vizier_magic_wire::ObjectGroupChoiceKind::SacrificePermanents,
        );
        assert_eq!((choice.minimum, choice.maximum), (0, 3));
        let source = object_in(&chooser, None, ZoneKind::Battlefield, DREAD);
        let bears: Vec<_> = choice
            .candidates
            .iter()
            .copied()
            .filter(|object| *object != source)
            .collect();
        assert!(choice.candidates.contains(&source));
        assert_eq!(bears.len(), 2);
        assert!(bears.iter().all(|object| {
            chooser
                .current_characteristics(*object)
                .unwrap()
                .power
                .unwrap()
                .get()
                == 6
        }));
        let opponent = chooser
            .state()
            .active_flow_context()
            .unwrap()
            .objects_in(
                chooser
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .location(ZoneKind::Battlefield, None)
                    .unwrap(),
            )
            .unwrap()
            .iter()
            .copied()
            .find(|object| chooser.current_characteristics(*object).unwrap().controller == Some(B))
            .unwrap();
        assert!(!choice.candidates.contains(&opponent));
        for invalid in [vec![bears[0]], vec![bears[0], bears[0]], vec![opponent]] {
            let mut rejected = chooser.clone();
            let before = rejected.state().clone();
            let mut pending = rejected.pending_command_id().unwrap().0;
            assert!(matches!(
                submit(&mut rejected, &mut pending, A, command(&chooser, invalid)),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(rejected.state(), &before);
        }
        let mut wrong = chooser.clone();
        let before = wrong.state().clone();
        let mut pending = wrong.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut wrong, &mut pending, B, command(&chooser, vec![])),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(wrong.state(), &before);
        for (selection, grave_count, dread_dies) in [
            (vec![], 1, true),
            (vec![source], 1, true),
            (bears.clone(), 2, false),
        ] {
            let mut branch = chooser.clone();
            let mut pending = branch.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut branch, &mut pending, A, &command(&chooser, selection)),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(region(&branch, A, ZoneKind::Graveyard).len(), grave_count);
            assert_eq!(region(&branch, B, ZoneKind::Graveyard).len(), 0);
            let dread_definition = branch.card_pack().id_for_oracle(DREAD).unwrap();
            let flow = branch.state().active_flow_context().unwrap();
            let in_grave = region(&branch, A, ZoneKind::Graveyard).iter().any(|id| {
                flow.object(*id)
                    .unwrap()
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == Some(dread_definition)
            });
            assert_eq!(in_grave, dread_dies);
            views(&branch, "resolved sacrifice");
        }
    }
}
