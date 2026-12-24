//! Exercise the public wire crate's domain types (distinct from lib-test's types).
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire as wire;
use wire::{MagicCommand, MagicEngine, MagicOutcome};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        wire::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: wire::CommandOrigin::Player,
        },
        command,
    )
}

fn view(engine: &MagicEngine, viewer: PlayerId) -> (wire::PlayerView, wire::ViewerProjection) {
    let pack = engine.card_pack();
    let cursor = wire::recipient::ObservationCursor::new(
        wire::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: wire::recipient::CURSOR_SCHEMA,
        },
        wire::recipient::Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = wire::ViewerProjection::for_player_view(viewer, 1);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(wire::SemanticLocation {
                region: wire::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = wire::encode_player_view(&view).unwrap();
    let decoded = wire::decode_player_view(&bytes, pack).unwrap();
    assert_eq!(decoded, view);
    (decoded, projection)
}

fn both_views(engine: &MagicEngine) {
    for viewer in [A, B] {
        view(engine, viewer);
    }
}

pub(super) fn attacked_spell_views_and_issued_payment_round_trip() {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000a09", "name":"Generic Attacked Wire Spell",
        "layout":"normal", "type_line":"Instant", "mana_cost":"{G}",
        "oracle_text":"Cast this spell only during the declare attackers step and only if you've been attacked this step.\nDraw a card."
    });
    let line = |id: &str| {
        super::test_support::CARDS
            .lines()
            .find(|line| line.contains(id))
            .unwrap()
    };
    let native = super::test_support::node_fixture_pack(&format!(
        "{}\n{}\n{source}",
        line(super::test_support::FOREST),
        line(super::test_support::BEARS),
    ));
    let pack = wire::CardPack::from_compiled_catalog(
        native.catalog().clone(),
        native.ruleset().clone(),
        native.canonical_hash(),
    )
    .unwrap();
    let setup = wire::PuzzleSetup {
        life: [20, 20],
        cards: [
            ("Grizzly Bears", A, wire::state::ZoneKind::Battlefield),
            ("Forest", B, wire::state::ZoneKind::Battlefield),
            ("Forest", B, wire::state::ZoneKind::Library),
            (
                "Generic Attacked Wire Spell",
                B,
                wire::state::ZoneKind::Hand,
            ),
        ]
        .into_iter()
        .map(|(name, owner, zone)| wire::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([203; 16]), [203; 32], pack, &setup).unwrap();
    both_views(&engine);
    let object = |engine: &MagicEngine, name: &str| {
        engine
            .state()
            .active_objects()
            .find_map(|(id, state)| {
                (state.representation.card_like()?.card_definition()?
                    == engine.card_pack().id_for_name(name)?)
                .then_some(id)
            })
            .unwrap()
    };
    let attacker = object(&engine, "Grizzly Bears");
    let spell = object(&engine, "Generic Attacked Wire Spell");
    for id in 1..=4 {
        let holder = engine.project(A).priority.holder.unwrap();
        assert!(matches!(
            submit(&mut engine, holder, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(matches!(
        submit(
            &mut engine,
            A,
            5,
            MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                attacker_defenders: Vec::new(),
                bands: Vec::new(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, A, 6, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    both_views(&engine);
    let (_, mut projection) = view(&engine, B);
    let action = engine
        .player_view_action_for_command(
            &mut projection,
            B,
            &MagicCommand::CastSpell { object: spell },
        )
        .unwrap();
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(2), ClientCommandId(7))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    both_views(&engine);
    let pending = engine.pending_payment().unwrap();
    let payment = MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice: wire::ManaPaymentChoice::auto_pay(),
    };
    assert!(matches!(
        submit(&mut engine, B, 7, payment),
        MagicOutcome::Committed(_)
    ));
    both_views(&engine);
    for id in 8..=9 {
        let holder = engine.project(A).priority.holder.unwrap();
        assert!(matches!(
            submit(&mut engine, holder, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    both_views(&engine);
    assert!(engine.project(A).stack.is_empty());
}
