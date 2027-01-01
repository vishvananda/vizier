use crate::common::{issued, issued_payment, pass};
use crate::knight::{object_in, root, root_with_graph};
use crate::mana_tap::{A, B, FOREST, ISLAND, RING, activate, committed, fixture, permanent};
use vizier_core::{ClientCommandId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, SemanticObjectReference, SemanticReferenceTarget,
    SimulationError, Target, ViewerProjection,
};

const SOURCE: &str = include_str!("extraplanar_lens.jsonl");
const LENS: &str = "e48f9fc7-72cf-4c3a-b3b3-d237edc01310";
const WASTES: &str = "05d24b0c-904a-46b6-b42a-96a4d91a0dd4";

fn cast(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, LENS);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(&outcome, MagicOutcome::SuspendedPayment(_)));
    let mut acting = root(game, A).unwrap();
    let cost = acting.pending_payment().unwrap();
    let command = acting.pending_command_id().unwrap();
    committed(&issued_payment(&mut acting, &cost, command));
    match root(game, B) {
        Ok(waiter) => assert!(
            waiter
                .pending_payment()
                .is_none_or(|offer| offer.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("payment observer: {error:?}"),
    }
    let payment = game.pending_payment().unwrap();
    *id = game.pending_command_id().unwrap().0;
    committed(&issued_payment(game, &payment, ClientCommandId(*id)));
    *id += 1;
    for viewer in [A, B] {
        root(game, viewer).unwrap();
    }
    committed(&pass(game, id));
    let result = pass(game, id);
    assert!(matches!(
        &result,
        MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
    ));
}

fn announce(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_target_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert!(
        pending
            .choose_single(Target::Object(permanent(game, B, FOREST)))
            .is_none()
    );
    assert!(
        pending
            .choose_single(Target::Object(permanent(game, A, RING)))
            .is_none()
    );
    let target = permanent(game, A, FOREST);
    let command = pending.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &command));
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    let result = pass(game, id);
    assert!(matches!(
        &result,
        MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::Committed(_)
    ));
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert!(game.offers_optional_resolution(pending.source));
    assert_eq!(pending.candidates, [pending.source]);
}

fn answer(game: &mut MagicEngine, id: &mut u64, accept: bool) {
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!(pending.authority, A);
    let command = if accept {
        pending.choose(pending.source).unwrap()
    } else {
        pending.cancel()
    };
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command
        )
        .is_err()
    );
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &command));
}

fn check_mana(game: &MagicEngine, viewer: PlayerId, accept: bool) {
    root_with_graph(game, viewer, |graph| {
        assert!(graph.stack.is_empty());
        let pool = &graph.players.iter().find(|row| row.id == B).unwrap().mana;
        let mut green = 0;
        let mut blue = 0;
        for unit in pool {
            if unit.kind == ManaKind::Green {
                green += unit.amount.get();
            }
            if unit.kind == ManaKind::Blue {
                blue += unit.amount.get();
            }
        }
        assert_eq!(blue, 1);
        assert_eq!(green, if accept { 2 } else { 1 });
        assert!(
            graph
                .players
                .iter()
                .find(|row| row.id == A)
                .unwrap()
                .mana
                .is_empty()
        );
    })
    .unwrap();
}

#[test]
fn the_exiled_name_benefits_either_controller_only_after_acceptance() {
    let (mut game, mut id) = fixture(
        SOURCE,
        &[
            (LENS, A, ZoneKind::Hand),
            (FOREST, A, ZoneKind::Battlefield),
            (WASTES, A, ZoneKind::Battlefield),
            (RING, A, ZoneKind::Battlefield),
            (FOREST, B, ZoneKind::Battlefield),
            (ISLAND, B, ZoneKind::Battlefield),
        ],
    );
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    cast(&mut game, &mut id);
    match root(&game, B) {
        Ok(waiter) => assert!(
            waiter
                .pending_target_decision()
                .is_none_or(|offer| offer.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("target observer: {error:?}"),
    }
    let mut chooser = root(&game, A).unwrap();
    announce(&mut chooser, &mut id);
    for viewer in [A, B] {
        let mut branch = root(&chooser, viewer).unwrap();
        resolve(&mut branch, &mut id);
        assert!(
            root_with_graph(&branch, viewer, |graph| {
                let choice = graph.pending_object_choice.as_mut().unwrap();
                choice.candidates[0] = graph.battlefield[0].handle;
            })
            .is_err()
        );
        assert!(
            root_with_graph(&branch, viewer, |graph| {
                let opposing = graph
                    .battlefield
                    .iter()
                    .find(|row| row.characteristics.controller == Some(B))
                    .unwrap()
                    .handle;
                graph.stack[0].references.target_groups[0][0] =
                    SemanticReferenceTarget::Object(SemanticObjectReference::Present(opposing));
            })
            .is_err()
        );
        for accept in [true, false] {
            let mut decision = root(&branch, viewer).unwrap();
            answer(&mut decision, &mut id, accept);
            if accept {
                object_in(&decision, None, ZoneKind::Exile, FOREST);
            } else {
                permanent(&decision, A, FOREST);
            }
            let mut position = root(&decision, viewer).unwrap();
            committed(&pass(&mut position, &mut id));
            activate(&mut position, &mut id, B, ISLAND);
            activate(&mut position, &mut id, B, FOREST);
            check_mana(&position, viewer, accept);
        }
    }
}
