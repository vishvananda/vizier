//! Printed responses and unpayable face continuations.
use super::{
    A, B, BEAR, FOREST, ISLAND, PLAINS, SPLIT, SWORDS, THOPTER, act, fixture, fixture_with_mana,
    issued, issued_payment, object_in, pass, region, resolve, root, submit, tap_mana,
    view_roundtrip_and_root,
};
use vizier_content_magic::ManaColor;
use vizier_core::ClientCommandId;
use vizier_magic_wire::state::{ModeId, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

fn resolve_with_removed_target(game: &mut MagicEngine, id: &mut u64, face: u32, recipient: bool) {
    if face == 1 {
        tap_mana(game, id, B, ISLAND, 1);
    } else {
        tap_mana(game, id, B, FOREST, 3);
    }
    let spell = object_in(game, Some(B), ZoneKind::Hand, SPLIT);
    let MagicOutcome::SuspendedModes(modes) = act(
        game,
        id,
        MagicCommand::CastSpell { object: spell },
        recipient,
    ) else {
        panic!("split face choice")
    };
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::Suspended(targets) =
        act(game, id, modes.choose_one(ModeId(face)).unwrap(), recipient)
    else {
        panic!("target choice")
    };
    let target = object_in(game, None, ZoneKind::Battlefield, THOPTER);
    *id = game.pending_command_id().unwrap().0;
    let outcome = act(
        game,
        id,
        targets.choose_single(Target::Object(target)).unwrap(),
        recipient,
    );
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            if recipient {
                assert!(matches!(
                    issued_payment(game, &payment, ClientCommandId(*id)),
                    MagicOutcome::Committed(_)
                ));
                *id += 1;
            } else {
                crate::common::finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
            }
        }
        other => panic!("cast payment: {other:?}"),
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "targeted spell on stack");
    }

    // A responds to B's spell with the printed exile spell before it resolves.
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    tap_mana(game, id, A, PLAINS, 1);
    let swords = object_in(game, Some(A), ZoneKind::Hand, SWORDS);
    let command = MagicCommand::CastSpell { object: swords };
    let outcome = if recipient {
        issued(game, id, A, &command)
    } else {
        submit(game, id, A, command)
    };
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("response target choice: {outcome:?}")
    };
    let target = object_in(game, None, ZoneKind::Battlefield, THOPTER);
    *id = game.pending_command_id().unwrap().0;
    let command = choice.choose_single(Target::Object(target)).unwrap();
    let outcome = if recipient {
        issued(game, id, A, &command)
    } else {
        submit(game, id, A, command)
    };
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            if recipient {
                assert!(matches!(
                    issued_payment(game, &payment, ClientCommandId(*id)),
                    MagicOutcome::Committed(_)
                ));
                *id += 1;
            } else {
                crate::common::finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
            }
        }
        other => panic!("response payment: {other:?}"),
    }
    resolve(game, id);
    let exiled = object_in(game, None, ZoneKind::Exile, THOPTER);
    let flow = game.state().active_flow_context().unwrap();
    let exile = flow.location(ZoneKind::Exile, None).expect("shared exile");
    assert_eq!(flow.objects_in(exile).unwrap(), &[exiled]);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "target removed");
    }
    // Both passes must commit: Illusion must not ask for a color after its
    // only target leaves, and Reality must not destroy a replacement object.
    resolve(game, id);
    let flow = game.state().active_flow_context().unwrap();
    let exile = flow.location(ZoneKind::Exile, None).expect("shared exile");
    assert_eq!(flow.objects_in(exile).unwrap(), &[exiled]);
    assert!(region(game, A, ZoneKind::Graveyard).contains(&object_in(
        game,
        Some(A),
        ZoneKind::Graveyard,
        SWORDS
    )));
    assert!(region(game, B, ZoneKind::Graveyard).contains(&object_in(
        game,
        Some(B),
        ZoneKind::Graveyard,
        SPLIT
    )));
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        game.current_characteristics(bear).unwrap().colors.bits(),
        ManaColor::Green.runtime_bit()
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "illegal target resolved");
        let copy = root(game, viewer).expect("recipient root after illegal target resolution");
        object_in(&copy, None, ZoneKind::Exile, THOPTER);
        object_in(&copy, Some(A), ZoneKind::Graveyard, SWORDS);
        object_in(&copy, Some(B), ZoneKind::Graveyard, SPLIT);
        let copied_bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(
            copy.current_characteristics(copied_bear)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Green.runtime_bit()
        );
    }
}

#[test]
fn printed_illusion_reality_target_removed_before_resolution() {
    for face in [1, 2] {
        let (mut native, mut id) = fixture(false);
        for viewer in [A, B] {
            let mut branch = root(&native, viewer).expect("decoded independent root");
            let mut branch_id = 8000 + u64::from(viewer.0) * 100;
            resolve_with_removed_target(&mut branch, &mut branch_id, face, true);
        }
        resolve_with_removed_target(&mut native, &mut id, face, false);
    }
}

fn assert_unpayable_recipient_plan(game: &MagicEngine) {
    use vizier_core::Hash256;
    use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic_wire::{
        PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentFactsSource, SemanticLocation,
        SemanticRegionHandle, ViewerProjection,
    };
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: B,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(B, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let restored = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(restored, view);
    let facts = RecipientPaymentFactsSource;
    let recipient = restored.recipient();
    let request = recipient.search_request(&facts, &[], 1, [0; 32]);
    let report = vizier_magic_wire::plan_recipient_payment_with_picks(
        game.card_pack(),
        &request,
        restored.view(),
        &[],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("unpayable recipient planning must complete");
    assert!(
        !report.truncated,
        "an exhausted search does not prove refusal"
    );
    assert!(
        report.plan.is_none(),
        "unpayable face produced a payment plan"
    );
}

fn assert_unpayable_face(game: &mut MagicEngine, id: &mut u64, face: u32, recipient: bool) {
    use vizier_magic_wire::{CommandRejection, ManaPaymentChoice};
    let spell = object_in(game, Some(B), ZoneKind::Hand, SPLIT);
    let before = game.state().clone();
    let command = MagicCommand::CastSpell { object: spell };
    let offered = game
        .player_view_action_for_command(
            &mut vizier_magic_wire::ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_ok();
    let outcome = if recipient && offered {
        issued(game, id, B, &command)
    } else {
        submit(game, id, B, command)
    };
    if matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)) {
        assert_eq!(game.state(), &before);
        return;
    }
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("unpayable cast face choice: {outcome:?}")
    };
    *id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChooseModes {
        decision_id: modes.id,
        decision_revision: modes.expected_revision,
        modes: vec![ModeId(face)],
    };
    let before = game.state().clone();
    let outcome = if recipient && modes.choose_one(ModeId(face)).is_some() {
        issued(game, id, B, &command)
    } else {
        submit(game, id, B, command)
    };
    if matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay))
        || (modes.choose_one(ModeId(face)).is_none()
            && matches!(
                outcome,
                MagicOutcome::Rejected(CommandRejection::IllegalModeDecision)
            ))
    {
        assert_eq!(game.state(), &before);
        return;
    }
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("unpayable target choice: {outcome:?}")
    };
    let target = object_in(game, None, ZoneKind::Battlefield, THOPTER);
    *id = game.pending_command_id().unwrap().0;
    let before = game.state().clone();
    let command = targets.choose_single(Target::Object(target)).unwrap();
    let outcome = if recipient {
        issued(game, id, B, &command)
    } else {
        submit(game, id, B, command)
    };
    if matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)) {
        assert_eq!(game.state(), &before);
        return;
    }
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("unpayable payment choice: {outcome:?}")
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "unpayable payment");
    }
    assert_unpayable_recipient_plan(game);
    let before = game.state().clone();
    *id = game.pending_command_id().unwrap().0;
    let outcome = submit(
        game,
        id,
        B,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "{outcome:?}"
    );
    assert_eq!(game.state(), &before);
}

#[test]
fn printed_illusion_reality_refuses_insufficient_and_wrong_color_mana() {
    // All sources are floated before the cast so the planner cannot find an
    // unmentioned land: zero or green for {U}, two green or three blue for {2}{G}.
    for (face, islands, forests) in [(1, 0, 0), (1, 0, 1), (2, 0, 2), (2, 3, 0)] {
        let (mut native, mut id) = fixture_with_mana(false, islands, forests);
        tap_mana(&mut native, &mut id, B, ISLAND, islands);
        tap_mana(&mut native, &mut id, B, FOREST, forests);
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "illusion-reality", "unpayable before cast");
            let mut branch = root(&native, viewer).expect("decoded independent root");
            let mut branch_id = 9000 + u64::from(viewer.0) * 100;
            assert_unpayable_face(&mut branch, &mut branch_id, face, true);
        }
        assert_unpayable_face(&mut native, &mut id, face, false);
    }
}
