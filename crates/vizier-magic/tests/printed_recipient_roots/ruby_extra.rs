//! Re-entry and opposing attacks through independently restored views.
use super::helpers::*;
use crate::common::{finish_payment, pass};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CardLikeRepresentation, ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

fn battlefield_bears(game: &MagicEngine, controller: PlayerId) -> Vec<ObjectId> {
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied()
        .filter(|object| flow.objects().any(|(id, state)| id == *object
            && state.representation.card_like().and_then(CardLikeRepresentation::card_definition) == Some(definition)
            && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == controller)))
        .collect()
}

fn ruby_count(game: &MagicEngine) -> usize {
    let definition = game.card_pack().id_for_oracle(RUBY).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Hand, Some(A)).unwrap())
        .unwrap()
        .iter()
        .filter(|object| {
            flow.objects().any(|(id, state)| {
                id == **object
                    && state
                        .representation
                        .card_like()
                        .and_then(CardLikeRepresentation::card_definition)
                        == Some(definition)
            })
        })
        .count()
}

fn attack_step(game: &MagicEngine, player: PlayerId) -> bool {
    let flow = game.state().active_flow_context().unwrap();
    flow.flow().turn.player.active() == Some(player)
        && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
        && flow.flow().priority == PriorityState::Unavailable
}

#[test]
fn printed_ruby_reentry_retriggers_from_each_serialized_root() {
    let initial = fixture();
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("independent initial root");
        let mut id = 24000 + u64::from(viewer.0) * 100;
        advance(&mut game, &mut id, |g| attack_step(g, A));
        let bears = battlefield_bears(&game, A);
        assert_eq!(bears.len(), 3);
        assert!(matches!(
            issued(
                &mut game,
                &mut id,
                &MagicCommand::DeclareAttackers {
                    attackers: bears,
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![],
                }
            ),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(ruby_count(&game), 1);
        advance(&mut game, &mut id, |g| {
            g.state().active_flow_context().unwrap().flow().turn.phase == PhaseKind::PostcombatMain
        });
        paired(&game, "before re-entry spell");
        for recipient in [A, B] {
            let mut branch = root(&game, recipient).expect("independent pre-re-entry root");
            let mut action_id = id + u64::from(recipient.0) * 100;
            let original = object_in(&branch, None, ZoneKind::Battlefield, HOST);
            tap_mana(&mut branch, &mut action_id, A, PLAINS, 1);
            let blink = object_in(&branch, Some(A), ZoneKind::Hand, BLINK);
            let MagicOutcome::Suspended(choice) = issued(
                &mut branch,
                &mut action_id,
                &MagicCommand::CastSpell { object: blink },
            ) else {
                panic!("Cloudshift target decision")
            };
            paired(&branch, "re-entry target decision");
            action_id = branch.pending_command_id().unwrap().0;
            let outcome = issued(
                &mut branch,
                &mut action_id,
                &choice.choose_single(Target::Object(original)).unwrap(),
            );
            finish_payment(&mut branch, &mut action_id, outcome);
            assert!(matches!(
                pass(&mut branch, &mut action_id),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut branch, &mut action_id),
                MagicOutcome::Committed(_)
            ));
            let returned = object_in(&branch, None, ZoneKind::Battlefield, HOST);
            assert_ne!(original, returned, "zone change creates a new object");
            assert_eq!(ruby_count(&branch), 1);
            paired(&branch, "new Collector incarnation");
            advance(&mut branch, &mut action_id, |g| attack_step(g, A));
            let bears = battlefield_bears(&branch, A);
            assert!(matches!(
                issued(
                    &mut branch,
                    &mut action_id,
                    &MagicCommand::DeclareAttackers {
                        attackers: bears,
                        defender: B,
                        bands: vec![],
                        attacker_defenders: vec![],
                    }
                ),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut branch, &mut action_id),
                MagicOutcome::Committed(_)
            ));
            assert!(matches!(
                pass(&mut branch, &mut action_id),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(
                ruby_count(&branch),
                2,
                "new incarnation gets its own once-only trigger"
            );
            paired(&branch, "new incarnation triggered");
        }
    }
}

#[test]
fn printed_ruby_ignores_opponents_attack_from_each_root() {
    let initial = fixture();
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("independent initial root");
        let mut id = 26000 + u64::from(viewer.0) * 100;
        advance(&mut game, &mut id, |g| attack_step(g, B));
        let bears = battlefield_bears(&game, B);
        assert_eq!(bears.len(), 3);
        assert!(matches!(
            issued_as(
                &mut game,
                &mut id,
                B,
                &MagicCommand::DeclareAttackers {
                    attackers: bears,
                    defender: A,
                    bands: vec![],
                    attacker_defenders: vec![],
                }
            ),
            MagicOutcome::Committed(_)
        ));
        let flow = game.state().active_flow_context().unwrap();
        assert!(
            flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .is_empty()
        );
        assert_eq!(ruby_count(&game), 0);
        paired(&game, "opponent attacked");
    }
}

#[test]
fn printed_ruby_cannot_pay_red_cost_with_only_white() {
    use crate::knight::root_with_graph;
    use vizier_magic_wire::{AbilityActivation, ViewerProjection};
    let initial = fixture();
    for viewer in [A, B] {
        let mut game = root_with_graph(&initial, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
        })
        .expect("independent private root");
        let mut id = 28000 + u64::from(viewer.0) * 100;
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
        let host = object_in(&game, None, ZoneKind::Battlefield, HOST);
        let ordinal = game
            .card_pack()
            .abilities(game.card_pack().id_for_oracle(HOST).unwrap())
            .into_iter()
            .find(|ability| ability.activation.is_some())
            .unwrap()
            .ordinal;
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: host,
                ability_ordinal: ordinal,
            },
        };
        let before = game.state().clone();
        assert!(
            game.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command
            )
            .is_err(),
            "white mana must not pay the red requirement"
        );
        assert_eq!(game.state(), &before);
        paired(&game, "unaffordable pump");
    }
}
