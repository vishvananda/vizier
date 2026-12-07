//! Printed Umori entry choice and cost reduction survive independent roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{
    CHOSEN_CARD_TYPE_DESIGNATION, Duration, ModeId, RuleTag, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticCostSource, SemanticLocation, SemanticRegionHandle,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const UMORI: &str = "913383a1-9c0d-40a1-8c5a-b0a8a95c09a6";
const NATURALIZE: &str = "bdb3ca68-ec1f-4e16-81cc-d23f8f52c728";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("umori-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let rows = [
        (UMORI, A, ZoneKind::Hand),
        (NATURALIZE, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Hand),
        (BAUBLE, B, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed card definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let game = MagicEngine::new_puzzle(
        MatchId([204; 16]),
        [204; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("Umori printed-source puzzle");
    (game, 1)
}

fn choose_instant_on_entry(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 4);
    let umori = object_in(game, Some(A), ZoneKind::Hand, UMORI);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object: umori });
    finish_payment(game, id, outcome);

    for _ in 0..4 {
        if game.pending_mode_decision().is_some() {
            break;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedModes(_)
            ),
            "Umori entry resolution: {outcome:?}"
        );
    }
    let decision = game
        .pending_mode_decision()
        .expect("printed As Umori enters card-type choice")
        .clone();
    assert_eq!(decision.player, A);
    assert_eq!(decision.authority, A);
    let type_index = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .entries()
        .iter()
        .position(|entry| entry.external_id == "Instant")
        .expect("Instant registered card type");
    let mode = ModeId(u32::try_from(type_index).unwrap() + 1);
    assert!(decision.modes.contains(&mode));
    *id = game.pending_command_id().expect("entry-choice command").0;
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            modes: vec![mode],
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(game.pending_mode_decision().is_none());
}

fn recipient_graph(
    game: &MagicEngine,
    viewer: PlayerId,
) -> vizier_magic_wire::SemanticReferenceGraph {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("view cursor");
    let mut projection = vizier_magic_wire::ViewerProjection::for_player_view(viewer, 11);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("recipient view");
    let bytes = vizier_magic_wire::encode_player_view(&view).expect("encode player view");
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack())
        .expect("decode player view");
    assert_eq!(decoded, view);
    decoded.recipient().graph().clone()
}

fn assert_instant_choice(game: &MagicEngine, viewer: PlayerId) {
    let graph = recipient_graph(game, viewer);
    let umori_definition = game.card_pack().id_for_oracle(UMORI).unwrap();
    let row = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(umori_definition))
        .expect("public Umori row");
    let instant = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Instant")
        .unwrap();
    let [designation] = row.designations.as_slice() else {
        panic!("one chosen card-type designation must be visible to {viewer:?}");
    };
    assert_eq!(designation.kind, CHOSEN_CARD_TYPE_DESIGNATION);
    assert_eq!(designation.slot, 0);
    assert_eq!(designation.value, TypedValue::CardType(instant));
    assert_eq!(designation.source, SemanticCostSource::Rule(RuleTag(48)));
    assert_eq!(designation.duration, Duration::Permanent);
}

fn assert_naturalize_uses_discount(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 1);
    let bauble = object_in(game, None, ZoneKind::Battlefield, BAUBLE);
    crate::knight::cast_target(game, id, A, NATURALIZE, bauble);
    resolve(game, id);
    object_in(game, Some(A), ZoneKind::Graveyard, NATURALIZE);
    object_in(game, Some(B), ZoneKind::Graveyard, BAUBLE);
}

fn assert_bears_cannot_pay_the_undiscounted_cost(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 1);
    let bears = object_in(game, Some(A), ZoneKind::Hand, BEARS);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object: bears });
    match outcome {
        MagicOutcome::Rejected(CommandRejection::CannotPay) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().expect("payment command").0;
            let result = submit(
                game,
                id,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: vizier_magic_wire::ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(
                matches!(result, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                "unpaid nonmatching creature: {result:?}"
            );
        }
        other => panic!("one green must not pay the unmodified creature cost: {other:?}"),
    }
    object_in(game, Some(A), ZoneKind::Hand, BEARS);
}

#[test]
fn printed_umori_card_type_choice_and_discount_survive_both_recipient_roots() {
    let (mut live, mut id) = fixture();
    choose_instant_on_entry(&mut live, &mut id);

    for viewer in [A, B] {
        view_roundtrip_and_root(&live, viewer, "Umori, the Collector", "chosen Instant");
        assert_instant_choice(&live, viewer);
        let root = root(&live, viewer).expect("independent Umori designation root");
        assert_instant_choice(&root, viewer);

        let mut matching = root.clone();
        let mut matching_id = 1_000 + u64::from(viewer.0) * 100;
        assert_naturalize_uses_discount(&mut matching, &mut matching_id);

        let mut nonmatching = root;
        let mut nonmatching_id = 2_000 + u64::from(viewer.0) * 100;
        assert_bears_cannot_pay_the_undiscounted_cost(&mut nonmatching, &mut nonmatching_id);
    }
}
