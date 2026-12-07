//! Closed-loop native experiment. Every bot decision is searched over roots
//! built from the acting recipient's last fresh checkpoint, then dispatched
//! to the live game. A pending decision replays the public actions since the
//! last stable decision in every world.
//! Run `cargo run --release -p vizier-magic --example bot_match_native -- [games] [decisions] [worlds] [depth] [nodes]`.

use std::collections::BTreeMap;
use std::error::Error;
use std::time::{Duration, Instant};

use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::bot_search::SearchLimits;
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    CardPack, MagicEngine, MagicOutcome, RecipientCheckpoint, SemanticLocation,
    SemanticRegionHandle, SimulationAction, semantic_belief_search,
};

const UNLIMITED: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/unlimited-playtest.vzc"
));
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const FIREBREATHING: &str = "8603bf74-faab-4910-8e45-0f2e3b318efb";
const BRIGADE: &str = "10bc98b0-3fdc-46d1-8d3b-6d160e9dd62f";
const TROLL: &str = "d6329dcc-b450-482a-8ee3-45449f7a4b3d";
const UNICORN: &str = "c071be90-0531-40cc-af46-0cbe80c4ddd4";
const ANGEL: &str = "4b7ac066-e5c7-43e6-9e7e-2739b24a905d";
const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const HOLY: &str = "9357de36-f8be-4f49-b2c8-9fe9eaf82b07";
const RED_GREEN: &[&str] = &[
    FOREST,
    MOUNTAIN,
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
    GIANT,
    FIREBREATHING,
    BRIGADE,
    TROLL,
    BOLT,
    ELVES,
    GROWTH,
];
const WHITE_GREEN: &[&str] = &[
    PLAINS, FOREST, PLAINS, FOREST, PLAINS, FOREST, PLAINS, FOREST, UNICORN, BEARS, ANGEL, CRUSADE,
    HOLY, GROWTH, UNICORN, BEARS, PLAINS, FOREST, GROWTH, HOLY,
];
const PLAYERS: [PlayerId; 2] = [PlayerId(1), PlayerId(2)];

#[derive(Default)]
struct Metrics {
    decisions: u64,
    pending: u64,
    search: Duration,
    finished: u64,
    winners: BTreeMap<String, u64>,
    stops: BTreeMap<String, u64>,
    actions: BTreeMap<String, u64>,
    turns: Vec<u64>,
}

/// What a recipient knows at a stable decision: a fresh checkpoint.
fn capture(
    live: &MagicEngine,
    pack: &CardPack,
    viewer: PlayerId,
) -> Result<RecipientCheckpoint, String> {
    let scope = StreamScope {
        session: [7; 16],
        recipient: viewer,
        rules: pack.ruleset().hash(),
        content: pack.canonical_hash(),
        schema: CURSOR_SCHEMA,
    };
    let head = Position {
        sequence: 0,
        digest: Hash256::ZERO,
    };
    let cursor =
        ObservationCursor::new(scope, head).map_err(|error| format!("cursor: {error:?}"))?;
    live.recipient_checkpoint(viewer, cursor, |player, kind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64),
            container: None,
        })
    })
    .map_err(|error| format!("checkpoint: {error:?}"))
}

/// A deterministic shuffle of one decklist. The seat keeps the two players'
/// orders independent; the game index keeps successive games different.
fn shuffled(
    deck: &[vizier_content_magic::CardDefId],
    game: u8,
    seat: u64,
) -> Vec<vizier_content_magic::CardDefId> {
    let mut state = u64::from(game)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(seat.wrapping_mul(0xbf58_476d_1ce4_e5b9))
        | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut cards = deck.to_vec();
    for index in (1..cards.len()).rev() {
        let bound = u64::try_from(index).unwrap_or(0) + 1;
        let pick = usize::try_from(next() % bound).unwrap_or(0);
        cards.swap(index, pick);
    }
    cards
}

/// Plays one game; returns the reason it stopped early, if it did.
fn play(
    pack: &CardPack,
    decks: &BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>,
    (game, decisions, worlds): (u8, u64, usize),
    limits: SearchLimits,
    metrics: &mut Metrics,
) -> Result<(), String> {
    // `new_with_opening_hands` deals from the deck top without shuffling, so
    // every game would open on the same seven cards whatever the seed. The
    // list is shuffled here, per seat and per game, so a batch measures play
    // across real openings rather than one fixed draw.
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([game; 16]),
        [game.wrapping_add(40); 32],
        pack.clone(),
        [
            (PlayerId(1), shuffled(&decks[&PlayerId(1)], game, 1)),
            (PlayerId(2), shuffled(&decks[&PlayerId(2)], game, 2)),
        ],
        7,
    )
    .map_err(|error| format!("setup: {error:?}"))?;
    let mut stable = BTreeMap::new();
    let mut prefix = Vec::<SimulationAction>::new();
    for index in 0..decisions {
        if let Some(terminal) = live.project(PlayerId(1)).terminal {
            metrics.finished += 1;
            *metrics
                .winners
                .entry(format!("{:?}", terminal.winners))
                .or_default() += 1;
            return Ok(());
        }
        let actor = live.semantic_actor();
        let pending = live
            .semantic_reference_graph(actor)
            .map_err(|error| format!("graph: {error:?}"))?
            .pending;
        if pending {
            metrics.pending += 1;
        } else {
            for player in PLAYERS {
                stable.insert(player, capture(&live, pack, player)?);
            }
            prefix.clear();
        }
        let known = &stable[&actor];
        let mut seed = [game; 32];
        seed[..8].copy_from_slice(&index.to_le_bytes());
        let started = Instant::now();
        let report = semantic_belief_search(
            pack,
            &known.search_request(decks, &prefix, worlds, seed),
            limits,
        )
        .map_err(|error| format!("search: {error}"))?;
        metrics.search += started.elapsed();
        let decision = report.action.ok_or("search: no action")?;
        // A decision is carried out step by step in the live game.
        for (offset, action) in decision.steps.into_iter().enumerate() {
            let (meta, command) = live
                .semantic_dispatch(
                    &action,
                    ActorId(u64::from(actor.0)),
                    ClientCommandId(100_000 + index * 64 + offset as u64),
                )
                .map_err(|error| format!("dispatch: {error:?}"))?;
            if let MagicOutcome::Rejected(rejection) = live.submit(meta, command) {
                return Err(format!("live rejected {:?}: {rejection:?}", action.kind));
            }
            let kind = format!("{:?}", action.kind);
            let label = kind
                .split(['(', ' ', '{'])
                .next()
                .unwrap_or_default()
                .to_owned();
            *metrics.actions.entry(label).or_default() += 1;
            prefix.push(action);
        }
        metrics.decisions += 1;
    }
    metrics.turns.push(live.project(PlayerId(1)).turn.ordinal);
    Err("decision budget".to_owned())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args()
        .skip(1)
        .map(|value| value.parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    let arg = |index: usize, default: u64| args.get(index).copied().unwrap_or(default);
    let games = u8::try_from(arg(0, 2))?;
    let decisions = arg(1, 400);
    let worlds = usize::try_from(arg(2, 4))?;
    let limits = SearchLimits {
        max_depth: u16::try_from(arg(3, 2))?,
        max_nodes: arg(4, 2_000),
        ..SearchLimits::default()
    };
    let pack = CardPack::from_artifact(UNLIMITED)?;
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).ok_or("unknown card"))
            .collect::<Result<Vec<_>, _>>()
    };
    let decks = BTreeMap::from([
        (PlayerId(1), deck(RED_GREEN)?),
        (PlayerId(2), deck(WHITE_GREEN)?),
    ]);
    let mut metrics = Metrics::default();
    for game in 0..games {
        let before = metrics.decisions;
        let result = play(
            &pack,
            &decks,
            (game, decisions, worlds),
            limits,
            &mut metrics,
        );
        println!(
            "game={game} decisions={} result={}",
            metrics.decisions - before,
            result
                .as_ref()
                .map_or_else(Clone::clone, |()| "finished".to_owned())
        );
        if let Err(reason) = result {
            let reason = reason.split(':').next().unwrap_or_default().to_owned();
            *metrics.stops.entry(reason).or_default() += 1;
        }
    }
    let average = metrics
        .search
        .checked_div(u32::try_from(metrics.decisions.max(1))?)
        .unwrap_or_default();
    println!(
        "games={games} finished={} decisions={} pending={} mean_search={average:?}",
        metrics.finished, metrics.decisions, metrics.pending
    );
    for (winners, count) in &metrics.winners {
        println!("  winners {winners}: {count}");
    }
    for (reason, count) in &metrics.stops {
        println!("  stopped {reason}: {count}");
    }
    println!("  turns reached {:?}", metrics.turns);
    for (action, count) in &metrics.actions {
        println!("  action {action}: {count}");
    }
    Ok(())
}
