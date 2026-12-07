use super::*;
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::ZoneKind;
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticLocation, SemanticRegionHandle, ViewerProjection,
};
use std::collections::BTreeMap;
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};

#[path = "recipient_preparation_retained_tests.rs"]
mod retained;

#[test]
fn standalone_channel_previews_repeat_life_cost_without_mutating_the_host() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .expect("pack");
    let channel = pack
        .id_for_oracle("d1b815d1-2848-40d4-a555-66822d1becbc")
        .expect("Channel");
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .expect("Forest");
    let cards = [channel, forest, forest]
        .into_iter()
        .map(|definition| crate::PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone: if definition == channel {
                ZoneKind::Hand
            } else {
                ZoneKind::Battlefield
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([177; 16]),
        [177; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("engine");
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object },
    ) else {
        panic!("payment");
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    for (player, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
        assert!(matches!(
            submit(&mut engine, player, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let before = engine.state().canonical_hash();
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(1),
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("view");
    let offer = view
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == crate::VisibleActionKind::TakeSpecialAction)
        .expect("life-paid action");
    assert!(offer.effect.is_none());
    assert!(offer.effect_handle.is_some());
    let decks = BTreeMap::from([
        (PlayerId(1), vec![channel, forest, forest]),
        (PlayerId(2), Vec::new()),
    ]);
    let prefix = Vec::new();
    let first = prepare_recipient_interactions(
        &pack,
        &view.recipient().search_request(&decks, &prefix, 1, [5; 32]),
        view.view(),
        PaymentPlanningLimits::default(),
    )
    .expect("prepare");
    let mana = first
        .mana
        .into_iter()
        .find(|entry| entry.offer_id == offer.id)
        .expect("Channel preview");
    let action = mana.action;
    let after = mana.after.expect("ready");
    assert_eq!(after.players[0].life, 19);
    assert_eq!(after.players[0].mana.colorless, 1);
    let second = prepare_recipient_interactions(
        &pack,
        &view
            .recipient()
            .search_request(&decks, &[action], 1, [5; 32]),
        view.view(),
        PaymentPlanningLimits::default(),
    )
    .expect("prefix");
    let after = second
        .mana
        .into_iter()
        .find(|entry| entry.offer_id == offer.id)
        .expect("repeated Channel")
        .after
        .expect("second ready");
    assert_eq!(after.players[0].life, 18);
    assert_eq!(after.players[0].mana.colorless, 2);
    assert_eq!(engine.state().canonical_hash(), before);
}
fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    engine.submit(meta, command)
}
