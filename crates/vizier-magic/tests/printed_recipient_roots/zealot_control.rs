//! Legal damage controls for Zealot's combat-only prevention.
use super::*;
use crate::knight::{resolve, tap_mana};

pub(super) fn assert_attacker_tapped(game: &MagicEngine) {
    let attacker = object_in(game, None, ZoneKind::Battlefield, ZEALOT);
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == attacker).unwrap().1;
    let ObjectRole::Permanent(permanent) = &object.role else {
        panic!("Zealot permanent")
    };
    assert!(permanent.tapped, "declaring an attacker taps Zealot");
}

pub(super) fn noncombat_and_combat(game: &MagicEngine, accepted: bool) {
    let mut branch = game.clone();
    let mut id = 9000;
    // Explicitly produce red from the single Mountain before casting Shock.
    tap_mana(&mut branch, &mut id, A, MOUNTAIN, 1);
    let shock = object_in(&branch, Some(A), ZoneKind::Hand, SHOCK);
    let outcome = submit(
        &mut branch,
        &mut id,
        A,
        MagicCommand::CastSpell { object: shock },
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("Shock target: {outcome:?}")
    };
    id = branch.pending_command_id().unwrap().0;
    let command = choice
        .choose_single(Target::Player(B))
        .expect("legal player target");
    let outcome = submit(&mut branch, &mut id, A, command);
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                view_roundtrip_and_root(&branch, viewer, "Zealot", "Shock payment");
            }
            let command = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: vizier_magic_wire::ManaPaymentChoice::Pay(
                    vizier_magic_wire::PaymentSelection {
                        floating: vec![0],
                        ..Default::default()
                    },
                ),
            };
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let action = branch
                .player_view_action_for_command(&mut projection, A, &command)
                .expect("issued Shock payment");
            let action = vizier_magic_wire::decode_recipient_action(
                &vizier_magic_wire::encode_recipient_action(&action),
            )
            .unwrap();
            let pending = branch.pending_command_id().unwrap();
            let (meta, bound) = branch
                .player_view_dispatch(&mut projection, &action, ActorId(101), pending)
                .expect("bind Shock payment");
            assert!(matches!(
                branch.submit(meta, bound),
                MagicOutcome::Committed(_)
            ));
            id = pending.0 + 1;
        }
        other => panic!("Shock payment: {other:?}"),
    }
    resolve(&mut branch, &mut id);
    assert_eq!(
        branch.state().root_instance().players[&B].life.get(),
        18,
        "unrelated noncombat damage remains legal"
    );
    assert_eq!(giant_damage(&branch), if accepted { 1 } else { 0 });
    advance(&mut branch, &mut id, |g| {
        g.state().active_flow_context().unwrap().flow().turn.phase == PhaseKind::PostcombatMain
    });
    assert_eq!(
        branch.state().root_instance().players[&B].life.get(),
        if accepted { 18 } else { 17 },
        "Zealot combat damage"
    );
    assert_attacker_tapped(&branch);
}
