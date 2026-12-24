//! Random games with real cards for the recipient codec tests.
use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CardPack, MagicEngine, MagicOutcome, SimulationActionKind};

pub(super) const OTHER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009941","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#;
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const FIREBREATHING: &str = "8603bf74-faab-4910-8e45-0f2e3b318efb";
const UNICORN: &str = "c071be90-0531-40cc-af46-0cbe80c4ddd4";
const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const HOLY: &str = "9357de36-f8be-4f49-b2c8-9fe9eaf82b07";
const RED_GREEN: &[&str] = &[
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    BEARS,
    ELVES,
    BEARS,
    GROWTH,
    BOLT,
    FIREBREATHING,
    BOLT,
    ELVES,
    GROWTH,
];
const WHITE_GREEN: &[&str] = &[
    PLAINS, FOREST, PLAINS, FOREST, PLAINS, FOREST, UNICORN, BEARS, CRUSADE, HOLY, GROWTH, UNICORN,
    BEARS, GROWTH, HOLY,
];

pub(super) fn pack() -> CardPack {
    vizier_magic::bench_boards::pack()
}

pub(super) fn game(pack: &CardPack, seed: u8) -> MagicEngine {
    let mut decks = decklists(pack);
    MagicEngine::new_with_opening_hands(
        MatchId([seed; 16]),
        [seed.wrapping_add(60); 32],
        pack.clone(),
        [
            (PlayerId(1), decks.remove(&PlayerId(1)).expect("deck")),
            (PlayerId(2), decks.remove(&PlayerId(2)).expect("deck")),
        ],
        7,
    )
    .expect("engine")
}

/// Plays one random step, preferring anything but passing so games reach
/// spells, auras, payments and combat. False once the game cannot continue.
pub(super) fn step(engine: &mut MagicEngine, state: &mut u64, command: u64) -> bool {
    let Ok(actions) = engine.semantic_legal_actions(64) else {
        return false;
    };
    if actions.actions.is_empty() {
        return false;
    }
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    let active = actions
        .actions
        .iter()
        .filter(|action| {
            !matches!(
                action.kind,
                SimulationActionKind::Pass
                    | SimulationActionKind::CancelPayment
                    | SimulationActionKind::CancelTarget
            )
        })
        .collect::<Vec<_>>();
    let draw = usize::try_from(*state >> 33).expect("index");
    let action = if active.is_empty() || draw % 5 == 0 {
        &actions.actions[draw % actions.actions.len()]
    } else {
        active[draw % active.len()]
    };
    // A payment is paid whole: a random game lets auto-pay plan it.
    if matches!(
        action.kind,
        SimulationActionKind::PaySource { .. }
            | SimulationActionKind::SpendFloating(_)
            | SimulationActionKind::SacrificeForPayment(_)
            | SimulationActionKind::RemoveCounterForPayment(_)
            | SimulationActionKind::CommitPayment
    ) && let Some(payment) = engine.pending_payment()
    {
        let meta = crate::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine
                .pending_command_id()
                .unwrap_or(ClientCommandId(command)),
            actor: ActorId(u64::from(action.player.0)),
            player: action.player,
            base_revision: engine.state().revision(),
            origin: crate::CommandOrigin::Player,
        };
        return !matches!(
            engine.submit(
                meta,
                crate::MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                },
            ),
            MagicOutcome::Rejected(_)
        );
    }
    let Ok((meta, command)) = engine.semantic_dispatch(
        action,
        ActorId(u64::from(action.player.0)),
        ClientCommandId(command),
    ) else {
        return false;
    };
    !matches!(engine.submit(meta, command), MagicOutcome::Rejected(_))
}

/// Both decks, as a search's decklists.
pub(super) fn decklists(pack: &CardPack) -> BTreeMap<PlayerId, Vec<CardDefId>> {
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    [
        (PlayerId(1), deck(RED_GREEN)),
        (PlayerId(2), deck(WHITE_GREEN)),
    ]
    .into()
}
