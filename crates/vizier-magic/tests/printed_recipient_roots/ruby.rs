//! Printed Ruby Collector's independent recipient continuation.
#[path = "ruby_helpers.rs"]
mod helpers;
use crate::common::pass;
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use helpers::*;
use vizier_core::{ActorId, ClientCommandId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PaymentSelection, ViewerProjection,
};

#[test]
fn printed_ruby_attack_conjure_payment_and_expiry_in_both_roots() {
    let original = fixture();
    for viewer in [A, B] {
        paired(&original, "initial");
        let mut game = root(&original, viewer).expect("independent initial root");
        let mut id = 10_000 + u64::from(viewer.0) * 100;
        advance(&mut game, &mut id, |g| {
            let flow = g.state().active_flow_context().unwrap();
            flow.flow().turn.player.active() == Some(A)
                && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
                && flow.flow().priority == PriorityState::Unavailable
        });
        let bears = attackers(&game);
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
        paired(&game, "attack trigger");
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let ruby = object_in(&game, Some(A), ZoneKind::Hand, RUBY);
        let ruby_def = game.card_pack().id_for_oracle(RUBY).unwrap();
        for observer in [A, B] {
            root_with_graph(&game, observer, |graph| {
                assert!(graph.visible_other_hands.is_empty());
                if observer == A {
                    assert!(
                        graph
                            .recipient_hand
                            .iter()
                            .any(|row| row.definition == ruby_def)
                    );
                }
            })
            .expect("independent conjured-card root");
        }
        advance(&mut game, &mut id, |g| {
            g.state().active_flow_context().unwrap().flow().turn.phase == PhaseKind::PostcombatMain
        });
        let mut stale_projection = ViewerProjection::for_player_view(A, 7);
        let stale_fence = game.player_view_fence();
        let stale = game
            .player_view_action_for_command(
                &mut stale_projection,
                A,
                &MagicCommand::CastSpell { object: ruby },
            )
            .expect("issued Ruby cast");
        let stale = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&stale),
        )
        .unwrap();
        let outcome = issued(
            &mut game,
            &mut id,
            &MagicCommand::CastSpell { object: ruby },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "zero-cost Ruby cast: {outcome:?}"
        );
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        let ruby = object_in(&game, None, ZoneKind::Battlefield, RUBY);
        let before = game.state().clone();
        assert!(
            game.player_view_dispatch_at(
                &stale_fence,
                &mut stale_projection,
                &stale,
                ActorId(101),
                ClientCommandId(id),
            )
            .is_err(),
            "the original issued fence is stale"
        );
        assert_eq!(
            game.state(),
            &before,
            "retained stale capability cannot mutate the state"
        );
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
        let mana = issued(
            &mut game,
            &mut id,
            &MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: ruby,
                    ability_ordinal: 0,
                    mana_kind: None,
                    counters_removed: None,
                    sacrifice: None,
                },
            },
        );
        assert!(
            matches!(mana, MagicOutcome::Committed(_)),
            "Ruby mana: {mana:?}"
        );
        let host = object_in(&game, None, ZoneKind::Battlefield, HOST);
        let ordinal = game
            .card_pack()
            .abilities(game.card_pack().id_for_oracle(HOST).unwrap())
            .into_iter()
            .find(|ability| ability.activation.is_some())
            .unwrap()
            .ordinal;
        let outcome = issued(
            &mut game,
            &mut id,
            &MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: host,
                    ability_ordinal: ordinal,
                },
            },
        );
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            id = game.pending_command_id().unwrap().0;
            let outcome = issued(
                &mut game,
                &mut id,
                &MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(PaymentSelection {
                        floating: vec![0, 1],
                        ..Default::default()
                    }),
                },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "pump payment: {outcome:?}"
            );
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "pump: {outcome:?}"
            );
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(power(&game, host), 2);
        assert!(
            attackers(&game)
                .into_iter()
                .all(|bear| power(&game, bear) == 3)
        );
        let flow = game.state().active_flow_context().unwrap();
        let enemy = flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied().find(|object| {
            flow.objects().any(|(id, state)| id == *object && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == B))
        }).expect("opponent bear");
        assert_eq!(power(&game, enemy), 2);
        paired(&game, "pump resolved");
        advance(&mut game, &mut id, |g| {
            let turn = &g.state().active_flow_context().unwrap().flow().turn;
            turn.player.active() == Some(B) && turn.step == Some(StepKind::Upkeep)
        });
        assert_eq!(power(&game, host), 1, "until-end-of-turn effect expired");
        assert!(
            attackers(&game)
                .into_iter()
                .all(|bear| power(&game, bear) == 2)
        );
        paired(&game, "next upkeep");
        advance(&mut game, &mut id, |g| {
            let flow = g.state().active_flow_context().unwrap();
            flow.flow().turn.player.active() == Some(A)
                && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
                && flow.flow().priority == PriorityState::Unavailable
        });
        let bears = attackers(&game);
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
        let flow = game.state().active_flow_context().unwrap();
        assert!(
            flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .is_empty(),
            "the same Collector has used its one trigger"
        );
        assert!(
            flow.objects_in(flow.location(ZoneKind::Hand, Some(A)).unwrap())
                .unwrap()
                .iter()
                .all(|object| {
                    flow.objects()
                        .find(|(id, _)| id == object)
                        .and_then(|(_, state)| state.representation.card_like())
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        != Some(ruby_def)
                }),
            "no second Ruby was conjured"
        );
        paired(&game, "same Collector attacks again");
    }
}

#[path = "ruby_extra.rs"]
mod extra;

#[path = "ruby_multi.rs"]
mod multiplayer;
