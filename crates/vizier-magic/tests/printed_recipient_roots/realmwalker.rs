//! Entry choices belong to individual sources. Only the controller sees the
//! top card, including while the cost of a library cast is still unpaid.
use crate::common::{issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ModeId, TypedValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const SOURCE: &str = include_str!("realmwalker.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WALKER: &str = "b81eaa2f-0554-41c6-bdf6-d1cb73b8f56f";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn puzzle(library: &[&str], forests: usize) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let rows = [
        (WALKER, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
    ];
    let cards = rows
        .into_iter()
        .chain(std::iter::repeat_n(
            (FOREST, A, ZoneKind::Battlefield),
            forests,
        ))
        .chain(library.iter().map(|card| (*card, A, ZoneKind::Library)))
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([122; 16]),
        [122; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

/// Check actual decoded facts before the audit supplies hidden hypotheses.
fn inspect(game: &MagicEngine, viewer: PlayerId, top: Option<&str>, types: &[&str]) -> MagicEngine {
    let pack = game.card_pack();
    root_with_graph(game, viewer, |graph| {
        let seen = top.filter(|_| viewer == A);
        assert_eq!(graph.library_top_look.contains(&A), seen.is_some());
        assert_eq!(graph.visible_library.len(), usize::from(seen.is_some()));
        if let Some(oracle) = seen {
            let card = &graph.visible_library[0];
            assert_eq!((card.owner, card.depth), (A, 0));
            assert_eq!(card.definition, pack.id_for_oracle(oracle).unwrap());
        }
        assert!(graph.library_cast_sources.is_empty());
        let choices = graph
            .battlefield
            .iter()
            .flat_map(|row| &row.designations)
            .filter_map(|record| {
                if let TypedValue::CreatureType(subtype) = record.value {
                    Some(subtype)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(choices.len(), types.len());
        for name in types {
            assert!(choices.contains(&pack.catalog().registries.subtypes.id_for(name).unwrap()));
        }
    })
    .expect("public position from recipient graph")
}

fn top(game: &MagicEngine) -> ObjectId {
    *region(game, A, ZoneKind::Library).last().unwrap()
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().expect("unpaid spell");
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
}

fn answer(game: &mut MagicEngine, id: &mut u64, name: &str) {
    let decision = game.pending_mode_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    assert_eq!((decision.minimum, decision.maximum), (1, 1));
    let mode = |name| {
        let subtype = game
            .card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for(name)
            .unwrap();
        ModeId(subtype.index() + 1)
    };
    assert!(decision.choose_modes(vec![mode("Forest")]).is_none());
    let command = decision.choose_modes(vec![mode(name)]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn enter(game: &mut MagicEngine, id: &mut u64, from: ZoneKind, name: &str) {
    let object = object_in(game, Some(A), from, WALKER);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        pay(game, id);
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(pass(game, id), MagicOutcome::SuspendedModes(_)));
    for viewer in [A, B] {
        let mut copy = root_with_graph(game, viewer, |graph| {
            let entry = graph.pending_entry_values.as_ref().unwrap();
            assert_eq!(entry.decision_player, A);
            assert!(entry.chosen.is_empty());
            if from == ZoneKind::Hand {
                assert!(graph.visible_library.is_empty());
            }
        })
        .expect("public entry continuation");
        answer(&mut copy, &mut 1000, name);
    }
    answer(game, id, name);
}

fn denied(game: &mut MagicEngine) {
    let before = game.state().canonical_hash();
    let object = top(game);
    let outcome = submit(game, &mut 1000, A, MagicCommand::CastSpell { object });
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(game.state().canonical_hash(), before);
}

#[test]
fn chosen_type_library_cast_hides_successor_through_payment() {
    let mut game = puzzle(&[CRAB, BEAR], 5);
    let mut id = 1;
    for viewer in [A, B] {
        inspect(&game, viewer, None, &[]);
    }
    enter(&mut game, &mut id, ZoneKind::Hand, "Bear");
    let mut chooser = inspect(&game, A, Some(BEAR), &["Bear"]);
    inspect(&game, B, Some(BEAR), &["Bear"]);
    let object = top(&chooser);
    let mut next = 1000;
    let outcome = issued(
        &mut chooser,
        &mut next,
        A,
        &MagicCommand::CastSpell { object },
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
    let mut restored = inspect(&chooser, A, Some(BEAR), &["Bear"]);
    assert!(matches!(
        root_with_graph(&chooser, B, |graph| {
            assert!(graph.is_private_wait_for(B));
            assert!(graph.visible_library.is_empty());
            assert!(graph.pending_payment.is_none());
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let pack = chooser.card_pack();
    let crab = pack.catalog().registries.subtypes.id_for("Crab").unwrap();
    let no_ability = root_with_graph(&chooser, A, |graph| {
        let source = graph
            .battlefield
            .iter_mut()
            .find(|row| {
                row.designations
                    .iter()
                    .any(|record| matches!(record.value, TypedValue::CreatureType(_)))
            })
            .unwrap();
        source.characteristics.abilities.retain(|id| {
            let ability = pack.catalog().ability(*id).unwrap();
            !ability.programs.continuous.iter().any(|program| {
                pack.catalog()
                    .program(*program)
                    .is_some_and(vizier_content_magic::has_static_play_permission)
            })
        });
        // Losing the cast ability alone leaves the independent look intact.
        graph.validate_library_top_look(pack).unwrap();
        assert!(graph.validate_library_permissions(pack).is_err());
    });
    assert!(no_ability.is_err());
    let rejected = root_with_graph(&chooser, A, |graph| {
        let designation = graph
            .battlefield
            .iter_mut()
            .flat_map(|row| &mut row.designations)
            .find(|value| matches!(value.value, TypedValue::CreatureType(_)))
            .unwrap();
        designation.value = TypedValue::CreatureType(crab);
        assert!(graph.validate_library_permissions(pack).is_err());
    });
    assert!(rejected.is_err());
    pay(&mut restored, &mut next);
    for viewer in [A, B] {
        inspect(&restored, viewer, Some(CRAB), &["Bear"]);
    }
    resolve(&mut restored, &mut next);
    for viewer in [A, B] {
        let copy = inspect(&restored, viewer, Some(CRAB), &["Bear"]);
        object_in(&copy, None, ZoneKind::Battlefield, BEAR);
    }
}

#[test]
fn changeling_and_two_independent_choices_survive_reconstruction() {
    let mut game = puzzle(&[CRAB, BEAR, WALKER], 8);
    let mut id = 1;
    enter(&mut game, &mut id, ZoneKind::Hand, "Crab");
    for viewer in [A, B] {
        inspect(&game, viewer, Some(WALKER), &["Crab"]);
    }
    enter(&mut game, &mut id, ZoneKind::Library, "Bear");
    for viewer in [A, B] {
        let mut copy = inspect(&game, viewer, Some(BEAR), &["Crab", "Bear"]);
        let object = top(&copy);
        let mut next = 1000;
        assert!(matches!(
            issued(&mut copy, &mut next, A, &MagicCommand::CastSpell { object }),
            MagicOutcome::SuspendedPayment(_)
        ));
        pay(&mut copy, &mut next);
        resolve(&mut copy, &mut next);
        object_in(&copy, None, ZoneKind::Battlefield, BEAR);
    }
}

#[test]
fn look_does_not_grant_wrong_type_or_survive_source_loss() {
    let mut game = puzzle(&[CRAB, BEAR], 5);
    let mut id = 1;
    enter(&mut game, &mut id, ZoneKind::Hand, "Crab");
    for viewer in [A, B] {
        denied(&mut inspect(&game, viewer, Some(BEAR), &["Crab"]));
    }
    let mut game = puzzle(&[CRAB, BEAR], 5);
    let mut id = 1;
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    enter(&mut game, &mut id, ZoneKind::Hand, "Bear");
    inspect(&game, A, Some(BEAR), &["Bear"]);
    let source = object_in(&game, None, ZoneKind::Battlefield, WALKER);
    crate::knight::cast_target(&mut game, &mut id, A, BOLT, source);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = inspect(&game, viewer, None, &[]);
        object_in(&copy, Some(A), ZoneKind::Graveyard, WALKER);
        denied(&mut copy);
    }
}
