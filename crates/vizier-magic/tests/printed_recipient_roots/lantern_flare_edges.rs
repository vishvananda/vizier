//! Printed Lantern Flare's cleave X boundaries through independent recipient roots.
use crate::common::{issued, issued_payment, submit};
use crate::knight::{object_in, resolve, root, tap_mana};
use crate::lantern_flare::{A, B, FLARE, GIANT, MOUNTAIN, PLAINS, fixture, life, marked, views};
use vizier_core::ClientCommandId;
use vizier_magic_wire::state::{CastMethod, ModeId, ObjectRole, RuleTag, VariableId, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, Target, VariableSelection,
    ViewerProjection,
};

fn stack(game: &MagicEngine, x: i64) {
    let object = object_in(game, None, ZoneKind::Stack, FLARE);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("printed Lantern Flare on stack")
    };
    assert_eq!(spell.cast_via, CastMethod::Alternative(RuleTag(702_148)));
    assert_eq!(spell.choices.modes, [ModeId(2)]);
    assert_eq!(spell.choices.variables[&VariableId(0)].get(), x);
    assert_eq!(
        spell
            .payment
            .payments
            .iter()
            .map(|p| p.amount.get())
            .sum::<i64>(),
        2 + x
    );
}

fn assert_invalid_x_unchanged(game: &MagicEngine, value: i64) {
    let mut rejected = game.clone();
    let choice = rejected.pending_variable_decision().unwrap();
    assert!(choice.choose_x(value.into()).is_none());
    let before = rejected.state().clone();
    let pending_id = rejected.pending_command_id().unwrap();
    let mut id = pending_id.0;
    let forged = MagicCommand::ChooseVariables {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        variables: vec![VariableSelection {
            variable: VariableId(0),
            value: value.into(),
        }],
    };
    assert!(matches!(
        submit(&mut rejected, &mut id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalVariableDecision)
    ));
    assert_eq!(rejected.state(), &before);
    assert_eq!(rejected.pending_command_id(), Some(pending_id));
    assert_eq!(rejected.pending_variable_decision(), Some(choice));
}

#[test]
fn printed_lantern_flare_cleave_x_edges_survive_recipient_roots() {
    let (mut initial, mut id) = fixture();
    tap_mana(&mut initial, &mut id, A, PLAINS, 1);
    tap_mana(&mut initial, &mut id, A, MOUNTAIN, 2);
    views(&initial, "edges before cast");

    for viewer in [A, B] {
        let mut cast = root(&initial, viewer).expect("pre-cast independent root");
        let mut next = 1000 + u64::from(viewer.0) * 100;
        let spell = object_in(&cast, Some(A), ZoneKind::Hand, FLARE);
        let outcome = issued(
            &mut cast,
            &mut next,
            A,
            &MagicCommand::CastSpell { object: spell },
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedModes(_)),
            "mode: {outcome:?}"
        );
        views(&cast, "edges mode choice");
        let mut mode_root = root(&cast, A).expect("mode authority root");
        let mode = mode_root.pending_mode_decision().expect("mode choice");
        next = mode_root.pending_command_id().unwrap().0;
        let outcome = issued(
            &mut mode_root,
            &mut next,
            A,
            &MagicCommand::ChooseModes {
                decision_id: mode.id,
                decision_revision: mode.expected_revision,
                modes: vec![ModeId(2)],
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedVariables(_)),
            "X: {outcome:?}"
        );
        views(&mode_root, "edges X choice");
        let chooser = root(&mode_root, A).expect("X authority root");
        let choice = chooser.pending_variable_decision().expect("X decision");
        assert_eq!(choice.authority, A);
        assert_eq!(choice.variables.len(), 1);
        assert_eq!(choice.variables[0].id, VariableId(0));
        assert_eq!(choice.variables[0].minimum.get(), 0);
        assert_eq!(choice.variables[0].maximum.get(), 1);
        assert_invalid_x_unchanged(&chooser, -1);
        assert_invalid_x_unchanged(&chooser, 2);

        let command = choice.choose_x(0_i64.into()).expect("zero X offered");
        let before = chooser.state().clone();
        assert!(
            chooser
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &command,
                )
                .is_err()
        );
        assert_eq!(chooser.state(), &before);
        let mut wrong = chooser.clone();
        let pending_id = wrong.pending_command_id().unwrap();
        let mut wrong_id = pending_id.0;
        assert!(matches!(
            submit(&mut wrong, &mut wrong_id, B, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(wrong.state(), &before);
        assert_eq!(wrong.pending_command_id(), Some(pending_id));
        assert_eq!(wrong.pending_variable_decision(), Some(choice));

        for x in [0_i64, 1] {
            let mut branch = root(&chooser, A).expect("independent X branch");
            let variable = branch.pending_variable_decision().unwrap();
            let command = variable.choose_x(x.into()).expect("boundary X offered");
            next = branch.pending_command_id().unwrap().0;
            let outcome = issued(&mut branch, &mut next, A, &command);
            assert!(
                matches!(outcome, MagicOutcome::Suspended(_)),
                "target: {outcome:?}"
            );
            views(&branch, "edges target choice");
            branch = root(&branch, A).expect("target authority root");
            let target = object_in(&branch, None, ZoneKind::Battlefield, GIANT);
            let land = object_in(&branch, None, ZoneKind::Battlefield, PLAINS);
            let decision = branch.pending_target_decision().unwrap();
            assert_eq!(decision.authority, A);
            assert!(decision.choose_single(Target::Object(land)).is_none());
            let command = decision
                .choose_single(Target::Object(target))
                .expect("printed creature target");
            next = branch.pending_command_id().unwrap().0;
            let outcome = issued(&mut branch, &mut next, A, &command);
            assert!(
                matches!(outcome, MagicOutcome::SuspendedPayment(_)),
                "payment: {outcome:?}"
            );
            views(&branch, "edges payment choice");
            branch = root(&branch, A).expect("payment authority root");
            let payment = branch.pending_payment().unwrap();
            assert_eq!(payment.authority, A);
            let payment_id = branch.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut branch, &payment, ClientCommandId(payment_id.0)),
                MagicOutcome::Committed(_)
            ));
            stack(&branch, x);
            views(&branch, "edges paid stack");
            for observer in [A, B] {
                let mut resolved = root(&branch, observer).expect("independent stack root");
                stack(&resolved, x);
                let mut resolve_id = 5000 + u64::from(observer.0) * 100;
                resolve(&mut resolved, &mut resolve_id);
                assert_eq!(marked(&resolved), x);
                assert_eq!(life(&resolved), 20 + x);
                object_in(&resolved, Some(A), ZoneKind::Graveyard, FLARE);
                views(&resolved, "edges resolved");
                for recipient in [A, B] {
                    let result = root(&resolved, recipient).expect("independent result root");
                    assert_eq!(marked(&result), x);
                    assert_eq!(life(&result), 20 + x);
                }
            }
        }
    }
}
