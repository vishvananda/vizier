//! Printed escape and its conditional counter choice in recipient roots.
const CHARGER_SOURCE: &str = r#"{"id":"2ed4901c-9b1e-4e0e-ae71-81cb10779f07","oracle_id":"8f94754d-fb2a-4634-a1de-049c82fa6f30","name":"Tizerus Charger","original_set_codes":[],"layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Pegasus","oracle_text":"Escape—{4}{B}, Exile five other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)\nThis creature escapes with your choice of a +1/+1 counter or a flying counter on it.","power":"3","toughness":"2","loyalty":null,"defense":null,"keywords":["Escape"],"produced_mana":null,"colors":["B"],"color_identity":["B"],"color_indicator":null,"games":["paper","mtgo"],"set":"mh2","collector_number":"101","scryfall_uri":"https://scryfall.com/card/mh2/101/tizerus-charger?utm_source=api","all_parts":[],"card_faces":[]}"#;

use crate::common::{issued, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{CounterKindId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentOutcomeScope,
    PaymentPlanningLimits, PendingManaPaymentDecision, PuzzleCard, PuzzleSetup,
    RecipientPaymentFactsSource, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHARGER: &str = "8f94754d-fb2a-4634-a1de-049c82fa6f30";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture(escape: bool) -> MagicEngine {
    let swamp = include_str!("varolz-sources.jsonl")
        .lines()
        .find(|line| line.contains(SWAMP))
        .expect("printed Swamp");
    let pack = wire_pack(&format!("{CHARGER_SOURCE}\n{swamp}\n"));
    let zone = if escape {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Hand
    };
    let mut rows = vec![(CHARGER, A, zone)];
    if escape {
        rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Graveyard), 5));
    }
    rows.extend(std::iter::repeat_n(
        (SWAMP, A, ZoneKind::Battlefield),
        if escape { 5 } else { 3 },
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([188; 16]),
        [188; 32],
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
        view_roundtrip_and_root(game, viewer, "Tizerus Charger", stage);
    }
}

fn main_phase(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("precombat main phase");
}

fn pay(game: &mut MagicEngine, escape: bool, pending: &PendingManaPaymentDecision) -> u64 {
    let parent = game.pending_command_id().expect("payment command");
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: A,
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
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let restored = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(restored, view);
    let offer = restored.view().payment.as_ref().expect("payment offer");
    assert_eq!(offer.authority, A);
    let picks: Vec<_> = offer
        .sacrifices
        .iter()
        .map(|candidate| candidate.id)
        .collect();
    assert_eq!(picks.len(), if escape { 5 } else { 0 });
    let facts = RecipientPaymentFactsSource;
    let request = restored.recipient().search_request(&facts, &[], 1, [0; 32]);
    let report = vizier_magic_wire::plan_recipient_payment_with_picks(
        game.card_pack(),
        &request,
        restored.view(),
        &picks,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("recipient payment planning");
    let plan = report.plan.expect("complete payment");
    let [step] = plan.decision.steps.as_slice() else {
        panic!("one complete payment")
    };
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(step),
    )
    .unwrap();
    assert_eq!(&action, step);
    let fence = game.player_view_fence();
    let before = game.state().clone();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            parent,
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    let (meta, bound) = game
        .player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), parent)
        .expect("payer can bind payment");
    let MagicCommand::ChoosePayment {
        decision_id,
        decision_revision,
        choice: ManaPaymentChoice::Pay(selection),
    } = &bound
    else {
        panic!("planner must bind a complete payment");
    };
    assert_eq!(
        (*decision_id, *decision_revision),
        (pending.id, pending.expected_revision)
    );
    let paid: std::collections::BTreeSet<_> = selection.sacrifices.iter().copied().collect();
    let offered: std::collections::BTreeSet<_> = pending.sacrifices.iter().copied().collect();
    if escape {
        assert_eq!(paid.len(), 5);
        assert_eq!(paid, offered);
    } else {
        assert!(paid.is_empty());
    }
    let out = game.submit(meta, bound);
    assert!(
        matches!(out, MagicOutcome::Committed(_)),
        "payment: {out:?}"
    );
    let after = game.state().clone();
    assert!(
        game.player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), parent)
            .is_err()
    );
    assert_eq!(game.state(), &after);
    parent.0 + 1
}

fn cast(game: &mut MagicEngine, id: &mut u64, escape: bool) {
    main_phase(game, id);
    views(game, "before cast");
    let zone = if escape {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Hand
    };
    let source = object_in(game, Some(A), zone, CHARGER);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: source });
    let MagicOutcome::SuspendedPayment(payment) = out else {
        panic!("cast must offer payment: {out:?}");
    };
    if escape {
        assert_eq!(payment.sacrifices.len(), 5, "five other cards offered");
        assert!(!payment.sacrifices.contains(&source));
        assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 6);
    }
    views(game, "payment continuation");
    *id = pay(game, escape, &payment);
    if escape {
        assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 0);
        let flow = game.state().active_flow_context().unwrap();
        assert_eq!(
            flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
                .unwrap()
                .len(),
            5
        );
    }
    object_in(game, None, ZoneKind::Stack, CHARGER);
    views(game, "paid spell on stack");
}

fn enter_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_variable_decision().is_some() {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedVariables(_)
            ),
            "escape entry: {out:?}"
        );
    }
    panic!("escaped entry choice was not offered");
}

fn assert_entry(game: &MagicEngine, answer: Option<i64>) {
    let object = object_in(game, None, ZoneKind::Battlefield, CHARGER);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let plus = state
        .counters
        .get(&CounterKindId(1))
        .map_or(0, |value| value.get());
    let flying = state
        .counters
        .get(&CounterKindId(57))
        .map_or(0, |value| value.get());
    let total: i64 = state.counters.values().map(|value| value.get()).sum();
    assert_eq!(
        (plus, flying, total),
        match answer {
            Some(0) => (1, 0, 1),
            Some(1) => (0, 1, 1),
            None => (0, 0, 0),
            _ => panic!("invalid fixture answer"),
        }
    );
    let current = game.current_characteristics(object).unwrap();
    let expected_plus = i64::from(answer == Some(0));
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (3 + expected_plus, 2 + expected_plus)
    );
    let keyword = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert_eq!(current.keywords.contains(&keyword), answer == Some(1));
}

#[test]
fn printed_tizerus_charger_escape_entry_choices_survive_recipient_roots() {
    let initial = fixture(true);
    views(&initial, "initial graveyard");
    for initial_viewer in [A, B] {
        let mut game = root(&initial, initial_viewer).expect("initial independent root");
        let mut id = 1000 + u64::from(initial_viewer.0) * 100;
        cast(&mut game, &mut id, true);
        enter_choice(&mut game, &mut id);
        let live = game
            .pending_variable_decision()
            .expect("escaped entry choice");
        assert_eq!((live.player, live.authority), (A, A));
        assert_eq!(live.spell, object_in(&game, None, ZoneKind::Stack, CHARGER));
        assert_eq!(live.variables.len(), 1);
        assert_eq!(
            (
                live.variables[0].minimum.get(),
                live.variables[0].maximum.get()
            ),
            (0, 1)
        );
        views(&game, "escaped entry choice");
        for answer in [0_i64, 1] {
            let command = live
                .choose(live.variables[0].id, answer.into())
                .expect("legal entry answer");
            assert!(
                game.player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &command
                )
                .is_err(),
                "observer cannot bind entry choice"
            );
            let mut chooser = root(&game, A).expect("independent authority root");
            let choice = chooser
                .pending_variable_decision()
                .expect("restored entry choice");
            assert_eq!((choice.player, choice.authority), (A, A));
            assert_eq!(
                (
                    choice.variables[0].minimum.get(),
                    choice.variables[0].maximum.get()
                ),
                (0, 1)
            );
            let command = choice
                .choose(choice.variables[0].id, answer.into())
                .expect("restored answer");
            let mut choice_id = chooser.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut chooser, &mut choice_id, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_entry(&chooser, Some(answer));
            views(&chooser, "escaped entry committed");
            for viewer in [A, B] {
                let branch = root(&chooser, viewer).expect("independent entered root");
                assert_entry(&branch, Some(answer));
            }
        }
    }
}

#[test]
fn printed_tizerus_charger_normal_cast_has_no_escape_entry_choice() {
    let initial = fixture(false);
    views(&initial, "initial hand");
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial independent root");
        let mut id = 3000 + u64::from(viewer.0) * 100;
        cast(&mut game, &mut id, false);
        for _ in 0..2 {
            let out = pass(&mut game, &mut id);
            assert!(
                matches!(out, MagicOutcome::Committed(_)),
                "ordinary entry cannot ask escape choice: {out:?}"
            );
            assert!(game.pending_variable_decision().is_none());
        }
        assert_entry(&game, None);
        views(&game, "ordinary entry");
        for recipient in [A, B] {
            let branch = root(&game, recipient).expect("ordinary entry independent root");
            assert_entry(&branch, None);
        }
    }
}
