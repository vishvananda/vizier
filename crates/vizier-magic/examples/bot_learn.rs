//! Fits a sparse linear leaf evaluator from self-play and plays it against
//! the hand-tuned material evaluator.
//!
//! ```text
//! bot_learn probe   [decisions] [games]           # can the engine play the roster
//! bot_learn capture OUT GAMES [stride] [nodes] [seats]  # self-play corpus
//! bot_learn train   CORPUS OUT [epochs] [rate] [lambda] [rank] [base]  # fit
//! bot_learn sweep   CORPUS [base]                  # which rate and epochs
//! bot_learn arena   LEFT RIGHT [pairs] [nodes] [depth]  # two evaluators, paired
//! bot_learn controls [pairs] [nodes] [depth]      # can the arena measure at all
//! bot_learn invariants GAMES SIDE...              # properties a value must keep
//! bot_learn one    DECK DECK [seed]              # one traced game
//! bot_learn score   CORPUS WEIGHTS...             # models on one corpus
//! bot_learn resolve GAMES [--driver=SIDE] SIDE...  # can a value order siblings
//! bot_learn harvest OUT [games]                   # positions with a proven answer
//! bot_learn tactics FILE SIDE...                  # score them against it
//! bot_learn inspect WEIGHTS [top]                 # read the fitted weights
//! bot_learn profile DECK DECK [seed] [nodes]      # where a real game's time goes
//! bot_learn profile-position STATE.pb [nodes] [repeats] [steps]  # one saved search
//! bot_learn rank-capture LIST OUT [WEIGHTS] [teacher nodes depth] [nodes depth]
//! bot_learn rank-fit DATA OUT [WEIGHTS] [lambda] [epochs]  # weights that rank as it
//! ```
//!
//! An arena side is `material`, `blind` or a weight file; `SIDE#NODES` gives
//! it a node budget, `SIDE#steps` a step horizon, `SIDE#settled` settled order. `VIZIER_LEARN_THREADS` caps the
//! workers a batch uses.
//!
//! `VIZIER_LEARN_SECONDS` and `VIZIER_LEARN_TURNS` set the wall clock a game
//! may take and the turn a standoff is declared on. Both bound a batch and
//! neither bounds a search, so the node budget stays the thing both seats
//! share; the decided rate stage C gates on is a function of all three.
//!
//! Every mode runs one search with one action set and one budget; only the
//! leaf evaluator changes. Budgets are nodes rather than wall clock, so a
//! slower evaluator never loses by searching less.

#[path = "support/learn_arena.rs"]
mod arena;
#[path = "support/learn_base.rs"]
mod base;
#[path = "support/learn_corpus.rs"]
mod corpus;
#[path = "support/learn_decks.rs"]
mod decks;
#[path = "support/learn_decks_shandalar.rs"]
mod decks_shandalar;
#[path = "support/learn_discriminate.rs"]
mod discriminate;
#[path = "support/learn_faults.rs"]
mod faults;
#[path = "support/learn_game.rs"]
mod game;
#[path = "support/learn_invariants.rs"]
mod invariants;
#[path = "support/learn_label.rs"]
mod label;
#[path = "support/learn_material.rs"]
mod material;
#[path = "support/learn_parallel.rs"]
mod parallel;
#[path = "support/learn_profile.rs"]
mod profile;
use profile::limits;
#[path = "support/learn_rank.rs"]
mod rank;
#[path = "support/learn_report.rs"]
mod report;
#[path = "support/learn_schema.rs"]
mod schema;
#[path = "support/learn_side.rs"]
mod side;
#[path = "support/learn_sweep.rs"]
mod sweep;
#[path = "support/learn_tactics.rs"]
mod tactics;
#[path = "support/learn_train.rs"]
mod train;
#[path = "support/learn_worlds.rs"]
mod worlds;

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::OnceLock;
use std::time::Instant;

use vizier_core::{Hash256, PlayerId};
use vizier_magic::CardPack;
use vizier_magic::bot_search::{
    BotMatchContext, DeckDisclosure, FeatureArtifactPins, LinearModel, MaterialEvaluator,
};

use base::base_logits;
use decks::Deck;
use game::{Disclosure, GameConfig, Outcome};

/// Every supported set in one pinned artifact, so the whole Revised monster
/// roster resolves. The Unlimited pack alone is missing the Arabian Nights
/// and Antiquities cards three of the recipes use.
const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));

/// Self-play uses the entire pinned pack as its legal pool and no format
/// policy. The zero format hash names that explicit unrestricted context;
/// hosted formats and narrower pools need different pins.
fn feature_pins() -> FeatureArtifactPins {
    static PINS: OnceLock<FeatureArtifactPins> = OnceLock::new();
    *PINS.get_or_init(|| {
        let pack = CardPack::from_artifact(PACK).expect("pinned playtest cardpack");
        FeatureArtifactPins::new(pack.canonical_hash(), Hash256::ZERO, pack.canonical_hash())
    })
}

/// A sixty-card game against twenty life runs past thirty turns; the probe
/// measured about twenty-two decisions a turn.
const MAX_DECISIONS: u64 = 3_000;

/// A game past this turn is a standoff, overridden by `VIZIER_LEARN_TURNS`.
///
/// Across 392 captured games at three node budgets, no game that produced a
/// winner ran past turn 36 and the median was 16 to 20, while every standoff
/// sat exactly on whatever the cap was. The cap therefore only ends games
/// that were never going to resolve, and where it sits trades the cost of
/// their last and widest turns against headroom over the longest decisive
/// game seen. Forty keeps four turns of that headroom and spares five turns
/// of the most expensive play in every standoff.
const MAX_TURNS: u64 = 40;

/// Wall clock one game may take, overridden by `VIZIER_LEARN_SECONDS`. This
/// bounds a batch, never a search.
///
/// It was 900 seconds for a measurement and 300 for a capture, and at 300 the
/// first arena cut 105 of 167 games off at turn 15 to 20, so two thirds of
/// the comparison was discarded and the same games were the ones a capture
/// needs for labels.
///
/// Raising it is the lever that actually moves the decided rate, and it was
/// measured rather than guessed. At 4,000 nodes and 1,800 seconds 52% of
/// games reached a result; halving the node budget bought only nine points,
/// because a decision costs enumeration and projection whatever the search
/// budget is. Dropping to 500 nodes reached 86% but turned a third of the
/// decisive games into standoffs, which is a decisive-looking measurement
/// with less in it. At 2,000 nodes, 3,600 seconds and a forty-turn cap, 82%
/// reach a result and the share with a winner stays at 50%, which is the
/// yield of the widest budget.
const GAME_SECONDS: f64 = 3_600.0;

/// The measurement's own budget, which is a parameter of a batch rather than
/// a constant of the program: the decided rate that stage C gates on depends
/// on both, and a run that changes one has to be able to say so.
fn clock() -> f64 {
    std::env::var("VIZIER_LEARN_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(GAME_SECONDS)
}

fn turn_cap() -> u64 {
    std::env::var("VIZIER_LEARN_TURNS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(MAX_TURNS)
}

/// Whether seats search the live position rather than the worlds their
/// player views admit, set by `VIZIER_OMNISCIENT`.
///
/// Every seat plays from the player view the match exports to it: the one
/// view a client renders, its recipient graph and knowledge, and the lists
/// the match discloses. The omniscient search reads the live game with its
/// hidden information fixed. It was the default while recipient roots could
/// not stand at the positions these decks reach -- 111 of 112 probe games
/// once stopped around turn five -- and it remains a control: what knowing
/// the hidden cards is worth, and a view-free check of the evaluator.
fn omniscient() -> bool {
    std::env::var_os("VIZIER_OMNISCIENT").is_some()
}

/// Nodes a search may visit. A wide combat board needs far more than the
/// browser's four thousand before any root candidate completes a horizon.
const NODES: u64 = 6_000;

/// Nodes a capture searches. A corpus is labelled by who won, so it wants
/// finished games above all, and a wide board at six thousand nodes costs
/// seconds a decision. Both seats still search the same budget.
const CAPTURE_NODES: u64 = 1_500;

/// Descent for the sparse model, and the most passes a fit may take before
/// it stops on validation.
///
/// A rate is a property of a corpus, so `sweep` is the step that chooses one
/// and this is only where a hand-run `train` starts. A previous version of
/// this comment claimed the shipped 0.05 was "fifty times too large" and set
/// 0.001; that was chosen and reported on the same eight test matchups. Chosen
/// on validation instead, 0.05 wins, and its test interval against the base
/// is [-0.013, +0.215] -- at eighty games no rate is distinguishable from
/// another, and the claim was noise. 0.05 is restored because it is what the
/// honest procedure picks, not because it has been shown to be right.
const TRAIN_RATE: f32 = 0.05;
const TRAIN_EPOCHS: u64 = 12;

/// How far a target looks past the position it labels, per decision.
///
/// `MuZero`'s blend is the one training detail from `MageZero` worth copying,
/// and the plan names it. It was 0.9 per captured row; at the median gap of
/// two decisions between captures that is about 0.95 a decision, which keeps
/// the targets the fits so far were run against while making the horizon a
/// property of the game rather than of the capture stride.
///
/// It is a judgement and not a fitted number: the validation loss is measured
/// against the game result, so choosing lambda on it would drive lambda to
/// one and train on outcomes alone. At 0.95 a target looks about twenty
/// decisions ahead -- roughly a turn -- so an early position's target is
/// almost entirely the search's own values and hardly the result.
const LAMBDA: f32 = 0.95;

/// Descent for the one-dimensional logistic link. It has two parameters, so
/// it converges in far fewer passes than the sparse model.
const LINK_STEPS: u64 = 600;
const LINK_RATE: f32 = 4.0;

/// How many of the largest weights the identity share reads.
const IDENTITY_TOP: usize = 40;

/// How hard a fit is pulled toward ordering a decision's candidates as the
/// search ordered them. Fitted on outcomes alone a model ordered the widest
/// contrast at 55% against the hand-written evaluator's 83%, so the default
/// is not zero.
const RANK: f32 = 1.0;

/// Nodes the harvest's driver searches, at depth one. It only has to reach
/// boards a game could reach; the answers come from the prover.
const HARVEST_NODES: u64 = 4_000;

/// Nodes the resolution diagnostic's driver searches. The measurement is of
/// the evaluator at a leaf, not of the play, so the play only has to be
/// ordinary.
const RESOLVE_NODES: u64 = 500;

/// Descent for the theory's own constants. Twenty-eight dense terms settle
/// in far fewer passes than a million sparse slots.
const MATERIAL_EPOCHS: u64 = 300;
const MATERIAL_RATE: f64 = 4.0;

/// The search budget every measurement uses. Depth and world count are the
/// browser opponent's; nodes are a parameter because the arena asks whether
/// the answer survives a deeper search.
type Decklists = BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>;

/// How many card definitions the pack holds, which bounds the schema's
/// identity parts. Reading it from the pack keeps the reconstructed key
/// space exactly as wide as the encoder's.
fn definitions(pack: &CardPack) -> u32 {
    u32::try_from(pack.catalog().cards.len()).unwrap_or(u32::MAX)
}

/// The process arguments after the mode, for the options a mode reads by
/// position rather than by name.
fn args_of() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// A floating-point command-line argument.
fn decimal(args: &[String], index: usize, default: f32) -> f32 {
    args.get(index)
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// The two seats' lists, through the match context that states what the bot
/// is permitted to know about them.
///
/// Both are exact here: a monster recipe is authored and the experiment holds
/// hidden information fixed. Going through the context is what makes that an
/// assertion rather than an assumption, and it is the contract a prior over
/// an undisclosed deck would be handed.
fn decklists(pack: &CardPack, first: &Deck, second: &Deck) -> Result<Decklists, String> {
    let context = BotMatchContext::new(
        pack,
        BTreeMap::from([
            (PlayerId(1), DeckDisclosure::Exact(first.resolve(pack)?)),
            (PlayerId(2), DeckDisclosure::Exact(second.resolve(pack)?)),
        ]),
    )
    .map_err(|error| error.to_string())?;
    context.bound_to(pack).map_err(|error| error.to_string())?;
    context.declared().map_err(|error| error.to_string())
}

/// One game to play: which decks, which shuffle.
struct Job {
    first: &'static Deck,
    second: &'static Deck,
    seed: u64,
    /// Which deck pairing this is, so a corpus can hold whole matchups out.
    matchup: u64,
}

/// Matchups a batch will play, past which the pairs are sampled.
///
/// Pairs grow as the square of the roster: eight decks are 28 matchups and
/// fifty-five are 1,485, so a batch that enumerated them all would be
/// fifty times the size at the same games-per-matchup and no more decisive
/// for it. Past this many the matchups are a deterministic sample, which
/// keeps a batch's cost a property of the batch rather than of how many
/// decks happen to exist.
const MAX_MATCHUPS: usize = 40;

/// How many matchups a batch plays, overridden by `VIZIER_LEARN_MATCHUPS`.
fn matchup_cap() -> usize {
    std::env::var("VIZIER_LEARN_MATCHUPS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(MAX_MATCHUPS)
}

/// The roster a batch plays, from `VIZIER_LEARN_ROSTER`.
///
/// # Errors
/// Names the rosters there are.
fn roster() -> Result<&'static [&'static Deck], decks::UnknownRoster> {
    decks::roster(&std::env::var("VIZIER_LEARN_ROSTER").unwrap_or_else(|_| "monsters".to_owned()))
}

/// Every unordered matchup crossed with `games` shuffles, sampled down to
/// [`matchup_cap`]. Seats are handled by playing each shuffle twice rather
/// than by ordering the pair, so the arena's pairing and the capture's
/// coverage use the same job list.
///
/// The sample keeps each matchup's own index, so holding matchups out of a
/// corpus still holds out whole pairings, and it is deterministic, so two
/// runs of a batch play the same games.
fn jobs(roster: &[&'static Deck], games: u64) -> Vec<Job> {
    let mut pairs = Vec::new();
    let mut matchup = 0_u64;
    for (index, first) in roster.iter().enumerate() {
        for second in roster.iter().skip(index + 1) {
            pairs.push((*first, *second, matchup));
            matchup += 1;
        }
    }
    let cap = matchup_cap();
    if pairs.len() > cap {
        // A fixed stride through a shuffled order: every deck keeps roughly
        // its share of the sample, which picking the first `cap` pairs in
        // enumeration order would not do -- that takes every pairing of the
        // first few decks and none of the rest.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        for index in (1..pairs.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let pick = usize::try_from(state % (index as u64 + 1)).unwrap_or(0);
            pairs.swap(index, pick);
        }
        pairs.truncate(cap);
        pairs.sort_unstable_by_key(|(_, _, matchup)| *matchup);
    }
    // `VIZIER_LEARN_ONLY=FIRST:SECOND` keeps one pairing, applied after the
    // sample so its matchup index and seeds are the ones the full batch
    // played. A fault the batch reported replays in minutes instead of
    // rerunning every game beside it.
    if let Ok(only) = std::env::var("VIZIER_LEARN_ONLY") {
        pairs.retain(|(first, second, _)| format!("{}:{}", first.name, second.name) == only);
    }
    let mut out = Vec::new();
    for (first, second, matchup) in pairs {
        for game in 0..games {
            out.push(Job {
                first,
                second,
                seed: game.wrapping_mul(7_919).wrapping_add(11),
                matchup,
            });
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map_or("probe", String::as_str);
    let pack = profile::pack(PACK)?;
    let number = |index: usize, default: u64| -> u64 {
        args.get(index)
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    match mode {
        "probe" => probe(&pack, number(1, MAX_DECISIONS), number(2, 1)),
        "capture" => capture(
            &pack,
            args.get(1).ok_or("capture needs an output path")?,
            args.get(5).map_or("material", String::as_str),
            number(2, 8),
            (number(3, 3), number(4, CAPTURE_NODES)),
        ),
        "train" => train_mode(
            &pack,
            args.get(1).ok_or("train needs a corpus path")?,
            args.get(2).ok_or("train needs an output path")?,
            number(3, TRAIN_EPOCHS),
            (decimal(&args, 4, TRAIN_RATE), decimal(&args, 5, LAMBDA)),
        ),
        "arena" => arena::run(
            &pack,
            (
                args.get(1).ok_or("arena needs a left side")?,
                args.get(2).map_or("material", String::as_str),
            ),
            number(3, 4),
            number(4, 2_000),
            u16::try_from(number(5, 4)).unwrap_or(4),
        ),
        "invariants" => invariants::run(&pack, number(1, 1), &args[2..]),
        "controls" => arena::controls(
            &pack,
            number(1, 1),
            number(2, 2_000),
            u16::try_from(number(3, 4)).unwrap_or(4),
        ),
        "one" => one_game(
            &pack,
            args.get(1).map_or("woodland-scout", String::as_str),
            args.get(2).map_or("goblin-raider", String::as_str),
            number(3, 11),
        ),
        "sweep" => sweep::run(
            &pack,
            args.get(1).ok_or("sweep needs a corpus path")?,
            &args[2..],
        ),
        "resolve" => resolve_mode(&pack, &args[2..], number(1, 2)),
        "profile" => {
            let first = decks::by_name(args.get(1).ok_or("profile needs two decks")?)
                .ok_or("unknown deck")?;
            let second = decks::by_name(args.get(2).ok_or("profile needs two decks")?)
                .ok_or("unknown deck")?;
            let decks = decklists(&pack, first, second)?;
            let config = GameConfig {
                pack: &pack,
                decks: &decks,
                seed: number(3, 11),
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(number(4, 2_000), 4),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            profile::run(&pack, &config)
        }
        "rank-capture" => rank::capture(&pack, &args),
        "rank-fit" => rank::fit(&args),
        "profile-position" => profile::position(
            &pack,
            args.get(1)
                .ok_or("profile-position needs a state snapshot")?,
            limits(number(2, 2_000), 4),
            u32::try_from(number(3, 3)).unwrap_or(3),
            args.get(4).is_none_or(|horizon| horizon != "steps"),
        ),
        "harvest" => harvest_mode(
            &pack,
            args.get(1).ok_or("harvest needs an output path")?,
            number(2, 2),
        ),
        "tactics" => tactics_mode(
            &pack,
            args.get(1).ok_or("tactics needs a case file")?,
            &args[2..],
        ),
        "score" => score_mode(
            &pack,
            args.get(1).ok_or("score needs a corpus path")?,
            &args[2..],
            decimal(&args, 0, LAMBDA),
        ),
        "inspect" => inspect(
            &pack,
            args.get(1).ok_or("inspect needs a weight file")?,
            usize::try_from(number(2, 40)).unwrap_or(40),
        ),
        other => Err(format!("unknown mode {other}").into()),
    }
}

/// Plays every matchup with the material evaluator on both seats and reports
/// what the engine could and could not do. This answers whether the roster is
/// playable before anything is fitted on it.
fn probe(pack: &CardPack, max_decisions: u64, games: u64) -> Result<(), Box<dyn Error>> {
    let roster = roster()?;
    println!("decks:");
    let mut unresolved = 0_u32;
    for deck in roster {
        let status = deck
            .resolve(pack)
            .map_or_else(|error| error, |_| "resolves".to_owned());
        if status != "resolves" {
            unresolved += 1;
        }
        println!("  {:22} {:3} cards  {status}", deck.name, deck.size());
    }
    println!(
        "{} of {} decks resolve against the pinned pack",
        roster.len() - unresolved as usize,
        roster.len()
    );
    let list = jobs(roster, games);
    println!("\n{} games, material evaluator both seats:", list.len());
    let started = Instant::now();
    let outcomes = parallel::map(
        &list,
        parallel::threads(),
        || MaterialEvaluator::new(pack.clone()),
        |evaluator, _, job| {
            let Ok(decks) = decklists(pack, job.first, job.second) else {
                return None;
            };
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions,
                worlds: 1,
                limits: limits(NODES, 4),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            let report = game::play(&config, evaluator, evaluator);
            Some((
                report.outcome,
                report.turns,
                report.decisions,
                report.error.clone(),
                (
                    report.search.as_secs_f64(),
                    report.decisions.saturating_sub(report.forced),
                    report.fallbacks,
                    report.carried,
                ),
            ))
        },
    );
    let mut finished = 0_usize;
    let mut unfinished = 0_usize;
    let mut failed = 0_usize;
    let mut turns = Vec::new();
    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut search, mut searched, mut fallbacks) = (0.0_f64, 0_u64, 0_u64);
    let (mut from_views, mut carried) = (0_u64, 0_u64);
    for (job, outcome) in list.iter().zip(&outcomes) {
        let Some((outcome, turn, decisions, error, cost)) = outcome else {
            failed += 1;
            continue;
        };
        search += cost.0;
        searched += cost.1;
        fallbacks += cost.2;
        for seat in cost.3 {
            from_views += seat.0;
            carried += seat.1;
        }
        if let Some(error) = error {
            failed += 1;
            let short = error.split(" at turn").next().unwrap_or(error);
            *reasons
                .entry(format!(
                    "{:16} vs {:16} {short}",
                    job.first.name, job.second.name
                ))
                .or_insert(0_usize) += 1;
            continue;
        }
        if matches!(outcome, Some(Outcome::Win(_) | Outcome::Draw)) {
            finished += 1;
            turns.push(*turn);
        } else {
            unfinished += 1;
            println!(
                "  {:16} vs {:16} unfinished at turn {turn}, {decisions} decisions",
                job.first.name, job.second.name
            );
        }
    }
    let mut ranked: Vec<(&String, &usize)> = reasons.iter().collect();
    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (reason, count) in ranked {
        println!("  {count:4}x {reason}");
    }
    turns.sort_unstable();
    println!(
        "\ndecided {finished}, unfinished {unfinished}, failed {failed}, {:.0}s",
        started.elapsed().as_secs_f64()
    );
    // What a searched decision costs, which is what a view-based seat pays
    // over the omniscient one: a view and a world built for each.
    #[expect(
        clippy::cast_precision_loss,
        reason = "decision counts are far below the f64 integer limit"
    )]
    let each = search * 1_000.0 / searched.max(1) as f64;
    println!(
        "searched {searched} decisions in {search:.0}s, {each:.0} ms each, \
         {fallbacks} static fallbacks"
    );
    if from_views > 0 {
        println!(
            "{carried} of {from_views} searches from a view followed the seat's last with \
             no hidden-to-visible zone exit (diagnostic only; not a world-reuse proof)"
        );
    }
    if !turns.is_empty() {
        println!(
            "turns: median {}, max {}",
            turns[turns.len() / 2],
            turns.last().copied().unwrap_or(0)
        );
    }
    Ok(())
}

/// One traced game, for reading where a matchup's time and turns go.
fn one_game(pack: &CardPack, first: &str, second: &str, seed: u64) -> Result<(), Box<dyn Error>> {
    let first = decks::by_name(first).ok_or("unknown deck")?;
    let second = decks::by_name(second).ok_or("unknown deck")?;
    let decks = decklists(pack, first, second)?;
    let evaluator = MaterialEvaluator::new(pack.clone());
    let config = GameConfig {
        pack,
        decks: &decks,
        seed,
        max_decisions: MAX_DECISIONS,
        worlds: 1,
        limits: limits(NODES, 4),
        seat_nodes: [None, None],
        seat_step_horizon: [false, false],
        seat_search: Default::default(),
        capture: false,
        capture_stride: 1,
        disclose: Disclosure::Undisclosed,
        max_turns: turn_cap(),
        max_seconds: clock(),
        trace: true,
        omniscient: omniscient(),
    };
    let started = Instant::now();
    // A fault names itself but not where it was raised or what state it was
    // raised in, and those are what a fix needs. Arming costs a state clone
    // a transition, so only this mode pays for it.
    vizier_magic::fault_capture::arm();
    let report = game::play(&config, &evaluator, &evaluator);
    let captured = vizier_magic::fault_capture::take();
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    if let Some(site) = &notes.site {
        println!("fault raised at {site}");
    }
    if let Some(subject) = &notes.subject {
        println!("fault subject {subject}");
    }
    if let Some(capture) = &captured {
        println!(
            "fault {:?} by {:?} on command {}",
            capture.fault,
            capture.player,
            &capture.command[..capture.command.len().min(400)]
        );
    }
    println!(
        "{} vs {}: {:?} turn {} after {} decisions, {:.1}s wall, {:.1}s search, {} leaf evals, {:?}",
        first.name,
        second.name,
        report.outcome,
        report.turns,
        report.decisions,
        started.elapsed().as_secs_f64(),
        report.search.as_secs_f64(),
        report.evaluations,
        report.error
    );
    println!("partial {} fallbacks {}", report.partial, report.fallbacks);
    Ok(())
}

/// Self-play across the roster with the material evaluator on both seats,
/// writing every sampled position and the result that labels it.
fn capture(
    pack: &CardPack,
    path: &str,
    generator: &str,
    games_per_matchup: u64,
    sampling: (u64, u64),
) -> Result<(), Box<dyn Error>> {
    let (stride, nodes) = sampling;
    // Which evaluator sits on both seats. A generation is regenerated by the
    // best evaluator there is, and the search values it backs up are the
    // labels the next fit learns from, so naming it is the whole of the
    // improvement loop's machinery.
    let seats = side::Side::parse(generator)?;
    let list = jobs(roster()?, games_per_matchup);
    println!(
        "{} games, {} on both seats, {nodes} nodes a search, stride {stride}",
        list.len(),
        seats.name()
    );
    let mut writer = corpus::Writer::create(path, feature_pins())?;
    let started = Instant::now();
    let mut ended = Ended::default();
    let mut done = 0_u64;
    let total = list.len();
    parallel::stream(
        &list,
        parallel::threads(),
        || seats.evaluator(pack),
        |evaluator, _, job| {
            let decks = decklists(pack, job.first, job.second).ok()?;
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(nodes, 4),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: true,
                capture_stride: stride,
                // Half the games disclosed and half not, by matchup and seed
                // so a pair of seat-swapped games shares a regime. Play is
                // undisclosed; the disclosed half is what tests whether
                // knowing the list is worth anything.
                disclose: if (job.matchup + job.seed).is_multiple_of(2) {
                    Disclosure::Disclosed
                } else {
                    Disclosure::Undisclosed
                },
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            // A long capture finds faults a short one does not, and by the
            // time it does the code may have moved on: deck pair and seed
            // reproduce a game only while nothing about the evaluator, the
            // schema, the budget or the engine has changed. A snapshot does
            // not expire, so a faulting run leaves one behind.
            let dump = std::env::var("VIZIER_LEARN_FAULTS").ok();
            if dump.is_some() {
                vizier_magic::fault_capture::arm();
            }
            let report = game::play(&config, evaluator, evaluator);
            let fault = dump.and_then(|directory| {
                let captured = vizier_magic::fault_capture::take();
                let raised = vizier_magic::fault_capture::notes();
                vizier_magic::fault_capture::disarm();
                report.error.as_ref()?;
                let label = format!("{}-{}-{}", job.first.name, job.second.name, job.seed);
                Some(faults::write(
                    &directory,
                    &label,
                    captured.as_ref(),
                    &raised,
                ))
            });
            Some((
                report,
                job.matchup,
                job.first.name,
                job.second.name,
                job.seed,
                fault,
            ))
        },
        |index, produced| {
            done += 1;
            let Some((report, matchup, first, second, seed, fault)) = produced else {
                return Ok(());
            };
            if let Some(error) = &report.error {
                // Named, because a fault at game 23 of a sampled roster is
                // not reproducible and `first vs second seed` is.
                eprintln!("  game {index} ({first} vs {second}, seed {seed}): {error}");
                if let Some(written) = fault {
                    eprintln!("    {written}");
                }
                return Ok(());
            }
            let Some(outcome) = report.outcome else {
                return Ok(());
            };
            ended.record(outcome, &report);
            let game = u64::try_from(index).unwrap_or(0);
            writer
                .write_game(game, matchup, outcome, &report.samples)
                .map_err(|error| error.to_string())?;
            if done.is_multiple_of(50) {
                println!(
                    "  {done}/{total} games, {ended}, {} samples, {:.0}s",
                    writer.samples(),
                    started.elapsed().as_secs_f64()
                );
            }
            Ok(())
        },
    )?;
    writer.finish()?;
    println!(
        "captured {total} games ({ended}), {} samples to {path} in {:.0}s",
        writer.samples(),
        started.elapsed().as_secs_f64()
    );
    ended.report_cut_off();
    Ok(())
}

/// How a batch's games ended. The decided rate is the multiplier on every
/// training generation and on every arena result, so it is counted rather
/// than inferred, and a standoff is counted apart from a game the clock cut
/// off: the first is a result and the second is a measurement that failed.
///
/// The cut-off games carry their own diagnosis. A game abandoned at turn
/// forty is nearly a standoff and a game abandoned at turn fifteen is pure
/// cost, and the two ask for different remedies, so the turns they reached
/// are kept rather than only counted. So is the share of decisions that were
/// taken without searching, because that is the part of a game's cost the
/// node budget cannot touch.
#[derive(Default)]
struct Ended {
    won: u64,
    standoff: u64,
    drawn: u64,
    unfinished: u64,
    cut_off_turns: Vec<u64>,
    decisions: u64,
    forced: u64,
    partial: u64,
    fallbacks: u64,
    search: f64,
}

impl Ended {
    fn record(&mut self, outcome: Outcome, report: &game::GameReport) {
        match outcome {
            Outcome::Win(_) => self.won += 1,
            Outcome::Draw => self.drawn += 1,
            Outcome::Standoff => self.standoff += 1,
            Outcome::Unfinished => {
                self.unfinished += 1;
                self.cut_off_turns.push(report.turns);
            }
        }
        self.decisions += report.decisions;
        self.forced += report.forced;
        self.partial += report.partial;
        self.fallbacks += report.fallbacks;
        self.search += report.search.as_secs_f64();
    }

    /// The share of games that reached a result of any kind.
    fn decided_share(&self) -> f64 {
        let total = self.won + self.standoff + self.drawn + self.unfinished;
        if total == 0 {
            return f64::NAN;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "game counts are far below the f64 integer limit"
        )]
        let share = (total - self.unfinished) as f64 / total as f64;
        share
    }

    /// What the cut-off games cost and how far they got.
    fn report_cut_off(&self) {
        let mut turns = self.cut_off_turns.clone();
        turns.sort_unstable();
        println!(
            "  decided {:.0}% of games; {} cut off at turns {:?}",
            self.decided_share() * 100.0,
            turns.len(),
            turns
        );
        #[expect(
            clippy::cast_precision_loss,
            reason = "decision counts are far below the f64 integer limit"
        )]
        let searched = (self.decisions - self.forced.min(self.decisions)) as f64;
        println!(
            "  {} decisions, {} forced, {:.0}s searching, {:.0} ms a searched decision",
            self.decisions,
            self.forced,
            self.search,
            if searched > 0.0 {
                self.search * 1_000.0 / searched
            } else {
                0.0
            }
        );
        // Printed every time, because it was never printed before and was
        // 41% of searched decisions when it was finally measured. A searched
        // decision that completed no ply is played from a partial first ply
        // or, failing that, blind; either way the budget is too small for the
        // board and the games are weaker than the evaluator.
        #[expect(
            clippy::cast_precision_loss,
            reason = "decision counts are far below the f64 integer limit"
        )]
        let share = |count: u64| {
            if searched > 0.0 {
                count as f64 * 100.0 / searched
            } else {
                0.0
            }
        };
        println!(
            "  no ply completed on {:.1}% of searched decisions: {:.1}% from a partial first ply, \
             {:.1}% from one static evaluation of each candidate",
            share(self.partial + self.fallbacks),
            share(self.partial),
            share(self.fallbacks)
        );
    }
}

impl std::fmt::Display for Ended {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} decided, {} standoff, {} drawn, {} cut off",
            self.won, self.standoff, self.drawn, self.unfinished
        )
    }
}

fn train_mode(
    pack: &CardPack,
    corpus_path: &str,
    out: &str,
    epochs: u64,
    tuning: (f32, f32),
) -> Result<(), Box<dyn Error>> {
    let (rate, lambda) = tuning;
    let mut rows = corpus::read(corpus_path, feature_pins())?;
    // A learning curve needs the same corpus at several sizes, and the
    // cheapest honest subsample is whole games: holding rows out of a game
    // would leak its result into the part kept.
    if let Some(limit) = std::env::var("VIZIER_LEARN_GAMES")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
    {
        // Only the training games are capped. Holding the held-out matchups
        // fixed is the whole point: subsampling both moves the yardstick
        // with the measurement, and a curve drawn that way says nothing.
        let mut games: Vec<u32> = rows
            .iter()
            .filter(|row| train::in_training(row))
            .map(|row| row.game)
            .collect();
        games.sort_unstable();
        games.dedup();
        let keep: std::collections::BTreeSet<u32> =
            games.into_iter().take(limit as usize).collect();
        rows.retain(|row| !train::in_training(row) || keep.contains(&row.game));
    }
    describe_corpus(&rows);
    let link = label::LogisticLink::fit(&rows, LINK_STEPS, LINK_RATE);
    let (fitted_loss, base_loss) = link.calibration(&rows);
    println!(
        "link: scale {:.4} offset {:+.4}, log loss {fitted_loss:.4} against base {base_loss:.4}",
        link.scale, link.offset
    );
    let targets = label::targets(&rows, link, lambda);
    println!(
        "targets: lambda {lambda:.2}, spread {:.4} where the game result alone spreads {:.4}",
        label::spread(&targets),
        label::spread(
            &rows
                .iter()
                .filter_map(corpus::Row::label)
                .collect::<Vec<_>>()
        )
    );
    let schema = schema::Schema::new(definitions(pack));
    let penalty = train::Penalty::default();
    println!(
        "penalty: identity {:.3}, characteristic {:.3}, shrunk by how often a slot was seen",
        penalty.identity, penalty.characteristic
    );
    let decay = train::decay_table(&rows, &schema, penalty);
    let rank = decimal(&args_of(), 6, RANK);
    println!("rank: {rank:.2}, the pull toward ordering a decision's candidates");
    let base = base_logits(&args_of(), 7, &rows, true)?;
    if !base.logits.is_empty() && rank > 0.0 {
        return Err(
            "a residual cannot be ranked yet: the corpus records a candidate's slots but \
             not the theory's counts for the position it reaches, so the ranking term \
             would ask the correction to order the pair without its base"
                .into(),
        );
    }
    let fit = train::Fit {
        rows: &rows,
        targets: &targets,
        decay: &decay,
        base: &base.logits,
        rank,
        epochs,
        rate,
    };
    let fitted = fit.run();
    report_fit(&fitted);
    report_identity(&schema, &fitted.model, pack);
    std::fs::write(out, fitted.model.to_pinned_text(feature_pins()))?;
    println!("weights written to {out}");
    if let Some((spec, units)) = &base.scale {
        base::write_scale(out, spec, *units)?;
        println!("scale written to {out}.base; play it as `{spec}+{out}`");
    }
    report_control(&fit, &schema, (out, fitted.loss))?;
    report_material(&rows, &targets, out)?;
    fit.report_ablation(&schema);
    Ok(())
}

/// The control the plan has argued for throughout: the same fit with every
/// identity family removed. If dropping the named cards does not cost
/// held-out loss, identity is buying memory rather than value, and the
/// characteristics-only weights are the ones to play.
fn report_control(
    fit: &train::Fit<'_>,
    schema: &schema::Schema,
    against: (&str, f32),
) -> Result<(), Box<dyn Error>> {
    let (out, full_loss) = against;
    let slots = schema.slots_of(&schema::IDENTITY);
    let control = fit.filtered(|slot| !slots.contains(&slot));
    println!("\ncharacteristics only, every identity family dropped:");
    println!(
        "  held-out matchup  {:.4}  accuracy {:.3}   against the full model's {full_loss:.4}",
        control.loss, control.accuracy
    );
    let path = beside(out, "characteristics");
    std::fs::write(&path, control.model.to_pinned_text(feature_pins()))?;
    println!("  weights written to {path}");
    Ok(())
}

/// The other control: the hand-written theory with its own constants fitted.
/// The sparse model has to beat this before anyone believes it learned
/// something a dozen numbers could not express.
fn report_material(rows: &[corpus::Row], targets: &[f32], out: &str) -> Result<(), Box<dyn Error>> {
    let fitted = material::fit(rows, targets, MATERIAL_EPOCHS, MATERIAL_RATE);
    println!("\nthe hand-written theory, fitted:");
    println!(
        "  held-out matchup  {:.4}  accuracy {:.3}   against a constant {:.4}",
        fitted.loss, fitted.accuracy, fitted.baseline_loss
    );
    let mut ranked: Vec<(f64, &str, f64)> = vizier_magic::bot_search::MaterialTerm::ALL
        .into_iter()
        .map(|term| {
            (
                fitted.weights.points(term),
                term.label(),
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "an asserted constant is a small integer"
                )]
                {
                    term.asserted() as f64
                },
            )
        })
        .collect();
    ranked.sort_by(|left, right| right.0.abs().total_cmp(&left.0.abs()));
    println!("  {:24} {:>10} {:>10}", "term", "fitted", "asserted");
    for (fitted_value, term, asserted) in ranked.into_iter().take(12) {
        println!("  {term:24} {fitted_value:>10.1} {asserted:>10.1}");
    }
    let path = beside(out, "material");
    std::fs::write(&path, fitted.weights.to_text())?;
    println!("  weights written to {path}");
    Ok(())
}

/// A sibling of the output path, so one train run leaves its controls beside
/// the model they are controls for.
fn beside(out: &str, suffix: &str) -> String {
    let path = std::path::Path::new(out);
    let stem = path.file_stem().map_or_else(
        || out.to_owned(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    path.with_file_name(format!("{stem}-{suffix}.txt"))
        .to_string_lossy()
        .into_owned()
}

/// What the corpus holds, including how much of it carries a search value:
/// a row with no value contributes no gradient of its own.
fn describe_corpus(rows: &[corpus::Row]) {
    let turns = rows.iter().map(|row| row.turn).collect::<Vec<_>>();
    let matchups = rows
        .iter()
        .map(|row| row.matchup)
        .collect::<std::collections::BTreeSet<_>>();
    let games = rows
        .iter()
        .map(|row| row.game)
        .collect::<std::collections::BTreeSet<_>>();
    println!(
        "corpus: {} rows from {} games over {} matchups, turns {}..{}",
        rows.len(),
        games.len(),
        matchups.len(),
        turns.iter().copied().min().unwrap_or(0),
        turns.iter().copied().max().unwrap_or(0)
    );
    let valued = label::with_values(rows);
    println!(
        "  {valued} rows carry a completed search value, {} do not",
        rows.len() - valued
    );
}

fn report_fit(fitted: &train::Fitted) {
    println!("log loss, constant predictor {:.4}", fitted.baseline_loss);
    println!(
        "  test matchups     {:.4}  accuracy {:.3}   (the number to report)",
        fitted.loss, fitted.accuracy
    );
    println!(
        "  gain over base    [{:+.4}, {:+.4}]   (95%, resampling test matchups; above zero is better)",
        fitted.gain_interval.0, fitted.gain_interval.1
    );
    println!(
        "  against target    {:.4}   (what the descent minimized)",
        fitted.target_loss
    );
    println!(
        "  validation        {:.4}  accuracy {:.3}   (where settings are chosen; not a result)",
        fitted.validation_loss, fitted.validation_accuracy
    );
    println!("occupied slots: {}", fitted.model.occupied());
}

/// Stage A's gate, read directly: whether the largest weights still price
/// named cards rather than the position.
fn report_identity(schema: &schema::Schema, model: &LinearModel, pack: &CardPack) {
    let (identity, counted) = schema.identity_share(model, IDENTITY_TOP);
    println!("identity share: {identity} of the {counted} largest weights price a named card");
    for (weight, slot) in schema.ranked(model).into_iter().take(8) {
        println!(
            "  {:+8.3}  {}",
            f64::from(weight) / 4_096.0,
            schema.describe(slot, pack)
        );
    }
}

/// Measures whether each named evaluator can tell the candidates at a
/// position apart, which is the only thing a leaf value is asked to do.
///
/// Every other measurement here scores a value by how well it predicts who
/// won. A value can predict well and order nothing, and the first run
/// recorded exactly that without naming the quantity. The games are played by
/// the hand-written evaluator so that every side is measured over the same
/// kind of position and none of them chooses its own.
/// Builds a set of positions whose right answers the prover established.
///
/// The driver only decides which positions come up; every verdict recorded
/// is the prover's, and the prover consults no evaluator at all. That is the
/// point: it is the one standard of correctness in this program that does
/// not come from the family of things being measured.
fn harvest_mode(pack: &CardPack, out: &str, games: u64) -> Result<(), Box<dyn Error>> {
    let list = jobs(roster()?, games);
    println!(
        "{} games searched for positions with a forced win",
        list.len()
    );
    let started = Instant::now();
    let found = parallel::map(
        &list,
        parallel::threads(),
        || MaterialEvaluator::new(pack.clone()),
        |driver, _, job| {
            let decks = decklists(pack, job.first, job.second).ok()?;
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                // Depth one: a static greedy policy, which is two orders of
                // magnitude cheaper than a real search and reaches the same
                // kind of board. Nothing the driver decides is recorded.
                limits: limits(HARVEST_NODES, 1),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            let mut cases = Vec::new();
            let attempts = tactics::harvest(
                &config,
                driver,
                (job.first.name, job.second.name),
                &mut cases,
            )
            .unwrap_or_default();
            Some((cases, attempts))
        },
    );
    let mut cases = Vec::new();
    let mut attempts = tactics::Attempts::default();
    for (found, counted) in found.into_iter().flatten() {
        cases.extend(found);
        attempts.absorb(counted);
    }
    let chance = if cases.is_empty() {
        f64::NAN
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "case counts are far below the f64 integer limit"
        )]
        let count = cases.len() as f64;
        cases.iter().map(tactics::Case::chance).sum::<f64>() / count
    };
    std::fs::write(out, tactics::to_text(&cases))?;
    println!(
        "{} proofs attempted, {} positions had a forced win, {} kept, written to {out}",
        attempts.tried,
        attempts.proven,
        cases.len()
    );
    println!(
        "picking at random would solve {:.1}% of them",
        chance * 100.0
    );
    println!("elapsed {:.0}s", started.elapsed().as_secs_f64());
    Ok(())
}

/// Scores evaluators against positions whose right answers are known.
fn tactics_mode(pack: &CardPack, path: &str, sides: &[String]) -> Result<(), Box<dyn Error>> {
    if sides.is_empty() {
        return Err("tactics needs at least one side".into());
    }
    let cases = tactics::from_text(&std::fs::read_to_string(path)?)?;
    let parsed = sides
        .iter()
        .map(|spec| side::Side::parse(spec))
        .collect::<Result<Vec<_>, _>>()?;
    println!("{} cases, {} evaluators", cases.len(), parsed.len());
    let started = Instant::now();
    let solved = parallel::map(
        &cases,
        parallel::threads(),
        || {
            parsed
                .iter()
                .map(|side| side.evaluator(pack))
                .collect::<Vec<_>>()
        },
        |evaluators, _, case| {
            // By name across every roster: a case records the deck it came
            // from, and which roster was in play when it was harvested is
            // not part of the case.
            let first = decks::by_name(&case.first)?;
            let second = decks::by_name(&case.second)?;
            let decks = decklists(pack, first, second).ok()?;
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: case.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(RESOLVE_NODES, 4),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            Some(
                evaluators
                    .iter()
                    .map(|evaluator| tactics::solves(&config, case, evaluator).unwrap_or(false))
                    .collect::<Vec<_>>(),
            )
        },
    );
    let mut totals = vec![0_u64; parsed.len()];
    let mut scored = 0_u64;
    for row in solved.into_iter().flatten() {
        scored += 1;
        for (total, solved) in totals.iter_mut().zip(row) {
            *total += u64::from(solved);
        }
    }
    println!("\nshare of forced wins taken, over {scored} replayed cases:");
    for (side, total) in parsed.iter().zip(&totals) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "case counts are far below the f64 integer limit"
        )]
        let share = *total as f64 / scored.max(1) as f64;
        println!("  {:28} {:>6.3}  ({total} of {scored})", side.name(), share);
    }
    println!("elapsed {:.0}s", started.elapsed().as_secs_f64());
    Ok(())
}

fn resolve_mode(pack: &CardPack, sides: &[String], games: u64) -> Result<(), Box<dyn Error>> {
    // Which evaluator *plays* decides which positions get measured, and an
    // evaluator is only ever asked to judge the positions its own play
    // reaches. Every reading before this one drove with the material
    // evaluator, so a learned model was scored on somebody else's game.
    let (driver_spec, sides) = match sides.split_first() {
        Some((first, rest)) if first.starts_with("--driver=") => {
            (first["--driver=".len()..].to_owned(), rest)
        }
        _ => ("material".to_owned(), sides),
    };
    if sides.is_empty() {
        return Err("resolve needs at least one side".into());
    }
    let driver = side::Side::parse(&driver_spec)?;
    let parsed = sides
        .iter()
        .map(|spec| side::Side::parse(spec))
        .collect::<Result<Vec<_>, _>>()?;
    let list = jobs(roster()?, games);
    println!(
        "{} games, {} evaluators measured over {}'s play",
        list.len(),
        parsed.len(),
        driver.name()
    );
    let started = Instant::now();
    let spreads = parallel::map(
        &list,
        parallel::threads(),
        || {
            (
                driver.evaluator(pack),
                parsed
                    .iter()
                    .map(|side| side.evaluator(pack))
                    .collect::<Vec<_>>(),
            )
        },
        |(driver, measured), _, job| {
            let decks = decklists(pack, job.first, job.second).ok()?;
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(RESOLVE_NODES, 4),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            let mut spreads = vec![discriminate::Spread::default(); measured.len()];
            for (evaluator, spread) in measured.iter().zip(&mut spreads) {
                let _ = discriminate::measure(&config, driver, evaluator, spread);
            }
            Some(spreads)
        },
    );
    let mut totals = vec![discriminate::Spread::default(); parsed.len()];
    for produced in spreads.into_iter().flatten() {
        for (total, one) in totals.iter_mut().zip(produced) {
            total.absorb(&one);
        }
    }
    println!("\nresolution is the share of an evaluator's variation a search can use:");
    for (side, spread) in parsed.iter().zip(&totals) {
        discriminate::report(side.name(), spread);
    }
    println!("elapsed {:.0}s", started.elapsed().as_secs_f64());
    Ok(())
}

/// Scores already-fitted models on one corpus, which is how one generation
/// is compared with the one before it.
///
/// A fit's loss on its own corpus is not comparable with another fit's loss
/// on another corpus: the corpora differ in how many of their games reached
/// a result and in how deeply each position was searched. Held out on one
/// corpus, the two numbers answer the same question.
fn score_mode(
    pack: &CardPack,
    corpus_path: &str,
    weights: &[String],
    lambda: f32,
) -> Result<(), Box<dyn Error>> {
    if weights.is_empty() {
        return Err("score needs at least one weight file".into());
    }
    let rows = corpus::read(corpus_path, feature_pins())?;
    describe_corpus(&rows);
    let link = label::LogisticLink::fit(&rows, LINK_STEPS, LINK_RATE);
    let targets = label::targets(&rows, link, lambda);
    let schema = schema::Schema::new(definitions(pack));
    println!(
        "\nheld-out matchups of {corpus_path}, lambda {lambda:.2}:\n  \
         {:28} {:>8} {:>8} {:>9} {:>10} {:>9}",
        "model", "loss", "target", "accuracy", "agreement", "identity"
    );
    for path in weights {
        let model = LinearModel::from_pinned_text(&std::fs::read_to_string(path)?, feature_pins())?;
        let scored = train::score(&rows, &targets, &model);
        let (identity, counted) = schema.identity_share(&model, IDENTITY_TOP);
        let name = std::path::Path::new(path)
            .file_stem()
            .map_or_else(|| path.clone(), |stem| stem.to_string_lossy().into_owned());
        println!(
            "  {name:28} {:>8.4} {:>8.4} {:>9.3} {:>10.3} {:>6}/{counted}   \
             over {} rows and {} pairs",
            scored.loss,
            scored.target_loss,
            scored.accuracy,
            scored.agreement,
            identity,
            scored.rows,
            scored.pairs
        );
    }
    Ok(())
}

/// Reads a fitted model back as the facts it prices. The key space is
/// enumerated from the schema rather than stored, so a weight file stays
/// small and a description is never stale.
fn inspect(pack: &CardPack, weights: &str, top: usize) -> Result<(), Box<dyn Error>> {
    let model = LinearModel::from_pinned_text(&std::fs::read_to_string(weights)?, feature_pins())?;
    let schema = schema::Schema::new(definitions(pack));
    let ranked = schema.ranked(&model);
    println!(
        "{} of {} occupied slots are reachable from the schema; the {top} largest:",
        ranked.len(),
        model.occupied()
    );
    for (weight, slot) in ranked.iter().take(top) {
        println!(
            "  {:+8.3}  {}",
            f64::from(*weight) / 4_096.0,
            schema.describe(*slot, pack)
        );
    }
    let (identity, counted) = schema.identity_share(&model, IDENTITY_TOP);
    println!("identity share: {identity} of the {counted} largest weights price a named card");
    Ok(())
}
