//! One closed-loop native game, with a chosen leaf evaluator per seat and an
//! optional capture of every position it passes through.
//!
//! Both seats run the same search, the same action set and the same budgets.
//! The only difference the arena introduces is how a quiet leaf is priced, so
//! a win rate here is attributable to the evaluator and not to the search.

use std::collections::BTreeMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use vizier_content_magic::{CardDefId, Layout};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::bot_search::{
    BeliefSearchReport, BotMatchContext, CompositionSummary, DeckDisclosure, LinearEvaluator,
    LinearModel, MaterialFeatures, SearchEvaluator, SearchLimits, SearchPosition, SearchScore,
    SearchTransition,
};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    CardPack, MagicEngine, MagicOutcome, PlayerView, SemanticLocation, SemanticRegionHandle,
    SimulationEvaluationObservation, ViewerProjection,
};

pub const PLAYERS: [PlayerId; 2] = [PlayerId(1), PlayerId(2)];

/// Rules work reaching one candidate of a contrast pair may take.
/// How many of a decision's candidates a capture keeps.
///
/// Six is fifteen ordering constraints a decision against the old two's one,
/// for under twice the row. More is better supervision and a bigger corpus;
/// the capture stride is the other end of that trade.
const CANDIDATES_KEPT: usize = 6;

const PAIR_WORK: u32 = 100_000;

/// A leaf evaluator chosen per seat. The arena seats one of each.
pub trait SeatEvaluator: SearchEvaluator<SimulationEvaluationObservation> {}
impl<T: SearchEvaluator<SimulationEvaluationObservation>> SeatEvaluator for T {}

/// How a game ended.
///
/// A game that ran out of turns and a game that ran out of wall clock are
/// not the same event and the first arena conflated them. Two boards neither
/// side can break through is a result: both evaluators reached it, and
/// scoring it half each keeps the pair. A game the clock cut off mid-play is
/// a measurement that failed, and counting it either way would be inventing
/// an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// One seat won.
    Win(PlayerId),
    /// The rules ended the game with no winner.
    Draw,
    /// Both players were still alive at the turn cap.
    Standoff,
    /// The wall clock or the decision budget ran out first.
    Unfinished,
}

/// What a search backed up at a position, from the acting seat's point of
/// view. A search that completed no root candidate has no value, and the
/// absence is recorded rather than filled in with a zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootValue {
    /// A [`vizier_magic::bot_search::SearchScore`]'s raw value.
    pub score: i32,
    pub completed_depth: u16,
}

/// Two candidates the search ranked against each other, with the positions
/// they reach as the encoders sees them.
///
/// This is the pair a leaf value exists to order. The chosen one is what the
/// search played; the other is a candidate it returned a lower value for, so
/// the order between them is known even though alpha-beta leaves the loser a
/// bound rather than an exact value. A model is scored offline by how often
/// it agrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidatePair {
    /// Each candidate the search backed up a value for, as the encoder sees
    /// the position it reaches, with that value.
    ///
    /// It used to be two -- the best and the worst -- which is one ordering
    /// constraint a decision. A decision offers on the order of a hundred
    /// candidates and the search values all of them, so keeping a spread of
    /// them turns one constraint into fifteen for less than twice the row.
    /// Dense supervision from the games already played is the cheapest thing
    /// this program has left, and it is most of where `AlphaZero`'s sample
    /// efficiency comes from.
    pub entries: Vec<(Vec<u32>, i32)>,
}

/// One captured position: the slots one seat's observation encodes to and the
/// counts the hand-written theory reads off it, kept until the game ends and
/// can label them, with the value the search found from here.
pub struct Sample {
    pub viewer: PlayerId,
    /// Who was about to decide, so the root value's sign is known.
    pub actor: PlayerId,
    pub turn: u64,
    /// Which decision of the game this position preceded.
    pub decision: u64,
    pub slots: Vec<u32>,
    pub features: MaterialFeatures,
    pub root: Option<RootValue>,
    /// The widest contrast among the root's candidates, from this sample's
    /// viewer. Absent where the search offered no choice or completed none.
    pub pair: Option<CandidatePair>,
}

/// What a game reports back.
#[derive(Default)]
pub struct GameReport {
    /// For each seat, its searched decisions from a view, how many of them
    /// followed one of its own with no hidden-to-visible zone exit, and
    /// where in the event log that seat last searched. This zone-exit
    /// diagnostic does not certify world or memo reuse.
    pub carried: [(u64, u64, usize); 2],
    /// Searches under `VIZIER_CARRY_WORLDS` that dealt the seat's last world
    /// again rather than a fresh one.
    pub worlds_reused: u64,
    pub outcome: Option<Outcome>,
    pub decisions: u64,
    pub turns: u64,
    pub search: Duration,
    pub evaluations: u64,
    pub interrupted: u64,
    /// Decisions where the search completed no ply and reached no candidate
    /// of the first one either, so the move was chosen by one static
    /// evaluation of each candidate. A count above a handful means the budget
    /// is wrong for the board, not that the evaluator is.
    pub fallbacks: u64,
    /// Decisions where no ply completed but the first reached some
    /// candidates, and the best of those was played.
    ///
    /// This used to be folded into `fallbacks` and played as the first
    /// enumerated action instead: 41% of searched decisions on the Shandalar
    /// roster at two thousand nodes. Every capture and every arena before
    /// this counter existed played that way.
    pub partial: u64,
    /// Decisions taken without searching because only one was legal.
    pub forced: u64,
    /// Searched decisions so far, by the seat that made them, which is what
    /// the capture stride counts.
    ///
    /// The stride used to count the game's global decision index, which
    /// includes forced passes; priority alternates strictly between seats,
    /// so whichever seat happened to act on even indices was captured and
    /// the other mostly was not. Per game the majority seat took a median of
    /// 66% of captures and up to 98%.
    pub searched_by: [u64; 2],
    pub samples: Vec<Sample>,
    pub error: Option<String>,
}

/// Whether each seat is told the other's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disclosure {
    /// Each seat reads the other's deck from the cards it has shown, over the
    /// legal pool's prior. This is what play does: the Adventure bot never
    /// knows the human's list.
    Undisclosed,
    /// Each seat is told the other's exact list.
    Disclosed,
}

/// How a game is set up and run.
pub struct GameConfig<'a> {
    pub pack: &'a CardPack,
    pub decks: &'a BTreeMap<PlayerId, Vec<CardDefId>>,
    /// Distinguishes shuffles; two games with one seed and swapped seats are
    /// a pair.
    pub seed: u64,
    pub max_decisions: u64,
    pub worlds: usize,
    pub limits: SearchLimits,
    /// Nodes each seat's search may spend, where it is not `limits`'s: a
    /// budget ladder plays one evaluator against itself at another budget.
    pub seat_nodes: [Option<u64>; 2],
    /// Seats whose search counts its horizon in game steps rather than in
    /// decisions, as every seat once did. A step horizon makes a whole step
    /// of a player's own announcements one ply, and on a board of repeatable
    /// abilities a search then completed no ply at all.
    pub seat_step_horizon: [bool; 2],
    /// How each seat's search differs from the default.
    pub seat_search: [SeatSearch; 2],
    /// Capture every position, from both seats' points of view.
    pub capture: bool,
    /// Sample one position in this many; one captures everything.
    pub capture_stride: u64,
    /// Whether each seat is told the other's list.
    ///
    /// The capture used to tell both, always, and nothing that plays ever
    /// told anyone: every trained composition token said `Disclosed` and every
    /// played one said `Pool`, `Few` or `Many`, so the composition families
    /// were fitted on buckets play never visits and silent on the ones it
    /// does. The Adventure bot never knows the human's list, so play is
    /// undisclosed; a capture records both regimes so the disclosed half can
    /// test whether knowing a list helps at all.
    pub disclose: Disclosure,
    /// A game past this turn is a standoff, not a result. Both evaluators
    /// meet the same cap, and an unfinished game scores for neither.
    pub max_turns: u64,
    /// Wall clock a single game may take before it is abandoned. This bounds
    /// a batch; it never bounds one search, so the node budget stays the
    /// thing both evaluators share.
    pub max_seconds: f64,
    /// Print each decision as it is taken.
    pub trace: bool,
    /// Search the live position directly instead of rebuilding sampled
    /// worlds from a recipient checkpoint. Hidden information is then held
    /// fixed rather than modelled, which isolates the evaluator; it is not
    /// how a deployed bot plays.
    pub omniscient: bool,
}

/// How one seat's search differs from the default, for an arena that
/// compares two ways of searching.
#[derive(Clone, Copy)]
pub struct SeatSearch {
    /// Orders an announcing edge by the board once its stack has resolved,
    /// as every seat once did, not as the edge leaves the position.
    pub settled_order: bool,
    /// How many quiet moves the search plays out past its horizon, when
    /// the seat says; see [`vizier_magic::bot_search::set_quiet_width`].
    pub quiet_width: vizier_magic::bot_search::QuietWidth,
    /// The depth the seat's search stops at, when not the arena's.
    pub max_depth: Option<u16>,
    /// Whether the seat's search plays out an event scheduled this turn.
    pub scheduled_completion: Option<bool>,
    /// Whether the seat's search leaves out targets an ability wastes.
    pub target_pruning: Option<bool>,
    /// Whether the seat's search goes straight through forced continuations.
    pub forced_continuations: Option<bool>,
    /// A deadline in ms for each of the seat's searches, as a browser has.
    pub deadline_ms: Option<u64>,
    /// The worlds the seat's search widens to, when the seat says.
    pub adaptive_worlds: Option<usize>,
    /// The share a null world takes in the seat's search, when it says.
    pub null_world: Option<f64>,
    /// Whether the seat searches by MCTS rather than alpha-beta.
    pub mcts: Option<bool>,
}

impl Default for SeatSearch {
    fn default() -> Self {
        Self {
            settled_order: false,
            quiet_width: vizier_magic::bot_search::QuietWidth::Default,
            max_depth: None,
            scheduled_completion: None,
            target_pruning: None,
            forced_continuations: None,
            deadline_ms: None,
            adaptive_worlds: None,
            null_world: None,
            mcts: None,
        }
    }
}

impl GameConfig<'_> {
    /// Whether `seat`'s search counts its horizon in decisions: always,
    /// unless the seat or `VIZIER_LEARN_HORIZON=steps` asks for game steps.
    /// Measured against the step horizon it played even, 0.486
    /// [0.426, 0.546], at a third of the time a decision and with no search
    /// left without a ply.
    pub fn decision_horizon(&self, seat: usize) -> bool {
        !self.seat_step_horizon[seat]
            && std::env::var("VIZIER_LEARN_HORIZON").as_deref() != Ok("steps")
    }

    /// Whether `seat`'s search orders its edges without settling their
    /// stacks: always, unless the seat asks. It played even against settled
    /// ordering, 0.500 [0.464, 0.536], for a further third off a decision.
    pub fn quick_order(&self, seat: usize) -> bool {
        !self.seat_search[seat].settled_order
    }

    /// Sets this thread's search settings for `seat`'s next search.
    pub fn set_quiet_width(&self, seat: usize) {
        vizier_magic::bot_search::set_quiet_width(self.seat_search[seat].quiet_width);
        vizier_magic::bot_search::set_scheduled_completion(
            self.seat_search[seat].scheduled_completion,
        );
        vizier_magic::bot_search::set_target_pruning(self.seat_search[seat].target_pruning);
        vizier_magic::bot_search::set_forced_continuations(
            self.seat_search[seat].forced_continuations,
        );
        vizier_magic::set_adaptive_worlds(self.seat_search[seat].adaptive_worlds);
        vizier_magic::set_null_world(self.seat_search[seat].null_world);
        vizier_magic::bot_search::set_mcts(self.seat_search[seat].mcts);
    }

    /// The limits `actor`'s search runs under, with a deadline from now
    /// when the seat has one.
    pub fn limits_for(&self, actor: PlayerId) -> SearchLimits {
        let seat = usize::from(actor != PlayerId(1));
        SearchLimits {
            max_nodes: self.seat_nodes[seat].unwrap_or(self.limits.max_nodes),
            max_depth: self.seat_search[seat]
                .max_depth
                .unwrap_or(self.limits.max_depth),
            // Asked for just before each search, so the clock starts there.
            deadline: self.seat_search[seat]
                .deadline_ms
                .map(vizier_magic::bot_search::Deadline::after_ms)
                .or(self.limits.deadline),
            ..self.limits
        }
    }
}

/// What a recipient is shown at a stable decision: the one player view the
/// match exports to it, encoded and decoded as a client receives it. The
/// search reads only this -- its graph, its knowledge and the lists the match
/// discloses -- and never the live game or the harness's decklists. Self-play
/// is a public-list match: search over an undisclosed list needs a prior over
/// unknown compositions that does not exist yet.
pub(crate) fn capture_view(
    live: &MagicEngine,
    pack: &CardPack,
    viewer: PlayerId,
    mut projection: ViewerProjection,
) -> Result<Seat, String> {
    let scope = StreamScope {
        session: live.match_id().0,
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
    let view = live
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .map_err(|error| format!("view: {error:?}"))?;
    let context = BotMatchContext::for_recipient(live, viewer, true)
        .map_err(|error| format!("view decks: {error:?}"))?;
    let view = view
        .with_deck_context(pack, context)
        .map_err(|error| format!("view decks: {error:?}"))?;
    let wire = vizier_magic::state::profile::span("view_wire");
    let bytes =
        vizier_magic_wire::encode_player_view(&view).map_err(|error| format!("view: {error:?}"))?;
    let view = vizier_magic_wire::decode_player_view(&bytes, pack)
        .map_err(|error| format!("view: {error:?}"))?;
    drop(wire);
    Ok(Seat {
        view,
        projection,
        carried: None,
        memo: vizier_magic::bot_search::SearchMemo::default(),
    })
}

/// Shows `player` its view as the game now stands, keeping the seat's memo
/// and, when `sharing`, its projection, so its handles stay those its earlier
/// views issued. Returns the hidden cards the seat's last search dealt.
fn recapture(
    engine: &MagicEngine,
    pack: &CardPack,
    stable: &mut BTreeMap<PlayerId, Seat>,
    (player, epoch, sharing): (PlayerId, u64, bool),
) -> Result<Option<vizier_magic::SemanticRootHypothesis>, String> {
    let previous = stable.remove(&player);
    let projection = previous.as_ref().filter(|_| sharing).map_or_else(
        || ViewerProjection::for_player_view(player, epoch),
        |seat| seat.projection.clone(),
    );
    let mut seat = capture_view(engine, pack, player, projection)?;
    let carried = previous.map(|previous| {
        seat.memo = previous.memo;
        previous.carried
    });
    stable.insert(player, seat);
    Ok(carried.flatten())
}

/// What a seat holds between stable decisions: the player view it was shown,
/// and the host's projection that issued the view's handles, through which
/// the steps the seat chooses bind back to commands.
pub(crate) struct Seat {
    pub(crate) view: PlayerView,
    pub(crate) projection: ViewerProjection,
    /// The hidden cards this seat's last search dealt, carried to its next
    /// under `VIZIER_CARRY_WORLDS` while they still fit its view.
    pub(crate) carried: Option<vizier_magic::SemanticRootHypothesis>,
    /// The memo this seat's searches share under `VIZIER_SHARE_MEMO`.
    memo: vizier_magic::bot_search::SearchMemo,
}

/// Detect hidden-to-visible zone exits since this seat's previous search.
/// This diagnostic omits visibility grants, in-place reveals, shuffles and
/// other knowledge changes. No exit does not certify that a carried world
/// still satisfies the view, or that a cross-root memo entry remains valid.
fn reveals_since(live: &MagicEngine, seat: PlayerId, from: usize) -> bool {
    // What the seat cannot see: its library and every other player's hand
    // and library. Its own hand is in its view, and in any world built from it.
    let secret = live
        .state()
        .active_instance()
        .players
        .iter()
        .flat_map(|(player, state)| {
            [
                (*player != seat).then_some(state.regions.hand),
                Some(state.regions.library),
            ]
        })
        .flatten()
        .collect::<Vec<_>>();
    live.batches()
        .get(from..)
        .unwrap_or_default()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            vizier_magic::state::MagicEventKind::ZoneChanged(batch)
            | vizier_magic::state::MagicEventKind::CardsDrawn { cards: batch, .. } => Some(batch),
            _ => None,
        })
        .flat_map(|batch| &batch.transitions)
        .any(|transition| {
            secret.contains(&transition.from.location.region)
                && transition
                    .successors
                    .iter()
                    .any(|successor| !secret.contains(&successor.to.location.region))
        })
}

/// The memo an omniscient search shares: the game's, or with
/// `VIZIER_SEAT_MEMO` one for each seat, as a single bot facing a person has
/// only its own searches to read back.
fn seat_memo(
    memo: &vizier_magic::bot_search::SearchMemo,
    actor: PlayerId,
) -> vizier_magic::bot_search::SearchMemo {
    thread_local! {
        static SEATS: std::cell::RefCell<BTreeMap<(usize, PlayerId), vizier_magic::bot_search::SearchMemo>> =
            const { std::cell::RefCell::new(BTreeMap::new()) };
    }
    if std::env::var_os("VIZIER_SEAT_MEMO").is_none() {
        return std::sync::Arc::clone(memo);
    }
    let game = std::sync::Arc::as_ptr(memo) as usize;
    SEATS.with_borrow_mut(|seats| {
        seats.retain(|(held, _), _| *held == game);
        std::sync::Arc::clone(seats.entry((game, actor)).or_default())
    })
}

/// Prints the actor's hand and offers at its main phase, for a traced game.
fn trace_hand(config: &GameConfig<'_>, engine: &MagicEngine, actor: PlayerId) {
    let view = engine.project(actor);
    if matches!(
        view.turn.phase,
        vizier_magic::state::PhaseKind::PrecombatMain
            | vizier_magic::state::PhaseKind::PostcombatMain
    ) && view.turn.active_player == Some(actor)
    {
        let hand: Vec<&str> = view
            .players
            .iter()
            .find(|player| player.id == actor)
            .map(|player| {
                player
                    .hand
                    .iter()
                    .filter_map(|card| config.pack.name_for_definition(card.definition))
                    .collect()
            })
            .unwrap_or_default();
        println!("    live hand of {actor:?}: {hand:?}");
        println!("    live offers: {}", view.actions.len());
    }
}

/// Keeps the position of a search that was hard, for the collection
/// `VIZIER_HARD_POSITIONS` builds.
fn keep_if_hard(
    engine: &MagicEngine,
    config: &GameConfig<'_>,
    decision: (u64, PlayerId),
    (nodes, depth, interrupted): (u64, u16, bool),
    (took, view, decision_horizon): (Duration, bool, bool),
) {
    // A search is hard when its budget ran out before a second ply, or it
    // took longer than `VIZIER_HARD_SECONDS` (eight seconds by default:
    // about eight times a searched decision's cost with the decision
    // horizon). A search that stopped at one ply because the game was
    // already decided is not.
    let slow = std::env::var("VIZIER_HARD_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8.0);
    if !(interrupted && depth <= 1) && took.as_secs_f64() < slow {
        return;
    }
    super::faults::write_hard_position(
        engine,
        &super::faults::HardSearch {
            game: &game_label(config),
            seed: config.seed,
            decision,
            nodes,
            depth,
            took,
            view,
            decision_horizon,
        },
    );
}

/// Names a game among a batch's for the files it leaves: its seed and a
/// digest of both lists, since a batch plays each seed in every matchup.
fn game_label(config: &GameConfig<'_>) -> String {
    let mut digest = vizier_core::CanonicalHasher::new(b"vizier-learn-game-label");
    for (player, cards) in config.decks {
        digest.u32(player.0);
        digest.u64(cards.len() as u64);
        for card in cards {
            digest.u32(card.index());
        }
    }
    let digest = digest.finish();
    format!(
        "{}-{:02x}{:02x}{:02x}{:02x}",
        config.seed, digest.0[0], digest.0[1], digest.0[2], digest.0[3]
    )
}

/// Whether seats search from their player views: always, except in the
/// omniscient control, which `VIZIER_RECIPIENT` can still send through them.
fn views(config: &GameConfig<'_>) -> bool {
    !config.omniscient || std::env::var_os("VIZIER_RECIPIENT").is_some()
}

/// A deterministic shuffle of one decklist. Two games with one seed deal the
/// same hands to the same seats, which is what makes an arena pair a pair.
fn shuffled(deck: &[CardDefId], seed: u64, seat: u64) -> Vec<CardDefId> {
    let mut state = seed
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

/// A game that starts with `count` permanents already in play for each seat,
/// as an Adventure encounter can: copies of distinct nonland, non-Aura
/// permanents from the seat's own list, made by the scenario rather than
/// taken from its deck, so neither list contains them. Bot play has broken on
/// such cards before, because a search deals hidden cards from the lists.
fn opening_scenario(
    config: &GameConfig<'_>,
    (identity, rng): ([u8; 16], [u8; 32]),
    count: usize,
) -> Result<MagicEngine, String> {
    let pack = config.pack;
    let eligible = |card: CardDefId| {
        pack.is_permanent(card)
            && !pack.is_land(card)
            && !pack.is_aura(card)
            && pack.get(card).is_some_and(|definition| {
                definition.layout == Layout::Normal && definition.faces.len() == 1
            })
    };
    let mut opening_permanents = Vec::new();
    for player in PLAYERS {
        let mut chosen = Vec::new();
        for card in shuffled(&config.decks[&player], config.seed, u64::from(player.0) + 8) {
            if chosen.len() < count && eligible(card) && !chosen.contains(&card) {
                chosen.push(card);
            }
        }
        opening_permanents.extend(
            chosen
                .into_iter()
                .map(|definition| vizier_magic::PinnedOpeningPermanent { player, definition }),
        );
    }
    MagicEngine::new_shuffled_pinned_scenario(
        MatchId(identity),
        rng,
        pack.clone(),
        vizier_magic::PinnedMatchDecks {
            main: [
                (PlayerId(1), config.decks[&PlayerId(1)].clone()),
                (PlayerId(2), config.decks[&PlayerId(2)].clone()),
            ],
            sideboards: [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
        },
        &vizier_magic::PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 7,
            starting_life: [20, 20],
            ante: false,
            opening_permanents,
        },
        Hash256::ZERO,
    )
    .map_err(|error| format!("setup: {error:?}"))
}

pub(crate) fn setup(config: &GameConfig<'_>) -> Result<MagicEngine, String> {
    let mut identity = [0_u8; 16];
    identity[..8].copy_from_slice(&config.seed.to_le_bytes());
    let mut rng = [0_u8; 32];
    rng[..8].copy_from_slice(&config.seed.wrapping_mul(0x9e37_79b9).to_le_bytes());
    rng[8..16].copy_from_slice(&config.seed.to_be_bytes());
    // `new_with_opening_hands` deals from the deck top without shuffling, so
    // an unshuffled list would open every game on the same seven cards: the
    // first vanilla trace drew six Craw Wurms and no land for thirty turns.
    // `new_shuffled_complete_match` shuffles inside the engine, but its
    // positions fail to export as a recipient checkpoint
    // (`IncompleteKnowledge`, turn four), so the harness shuffles the list
    // and keeps the constructor whose checkpoints the search can read.
    if let Some(count) = std::env::var("VIZIER_LEARN_OPENING")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
    {
        return opening_scenario(config, (identity, rng), count);
    }
    if std::env::var_os("VIZIER_ENGINE_SHUFFLE").is_some() {
        return MagicEngine::new_shuffled_complete_match(
            MatchId(identity),
            rng,
            config.pack.clone(),
            [
                (PlayerId(1), config.decks[&PlayerId(1)].clone()),
                (PlayerId(2), config.decks[&PlayerId(2)].clone()),
            ],
            7,
        )
        .map_err(|error| format!("setup: {error:?}"));
    }
    MagicEngine::new_with_opening_hands(
        MatchId(identity),
        rng,
        config.pack.clone(),
        [
            (
                PlayerId(1),
                shuffled(&config.decks[&PlayerId(1)], config.seed, 1),
            ),
            (
                PlayerId(2),
                shuffled(&config.decks[&PlayerId(2)], config.seed, 2),
            ),
        ],
        7,
    )
    .map_err(|error| format!("setup: {error:?}"))
}

/// Records both seats' view of the live position, so a sample exists for the
/// player who is not to move as well. Both are legitimate: the observation is
/// viewer limited either way. Returns where the samples landed, so the search
/// that follows can write its value onto them.
/// One encoder a seat, each the encoding a played evaluator would read.
///
/// Built from [`LinearEvaluator`] rather than from an encoder of its own, so
/// a row is recorded through exactly the code play evaluates through. Two
/// separate constructions drifted once: the capture told every seat the
/// opponent's list and play told none, and the composition families were
/// fitted on buckets play never visits.
struct Encoders {
    by_viewer: BTreeMap<PlayerId, LinearEvaluator>,
}

impl Encoders {
    /// Disclosed, each viewer is told the list its view discloses; searched
    /// omnisciently there is no view, and the harness's list stands in.
    fn new(config: &GameConfig<'_>, views: Option<&BTreeMap<PlayerId, Seat>>) -> Self {
        let mut by_viewer = BTreeMap::new();
        for viewer in PLAYERS {
            let mut evaluator = LinearEvaluator::new(config.pack.clone(), LinearModel::zeros());
            // Undisclosed, the shape is read from the cards of theirs each
            // position has shown, over the legal pool's prior, which is what
            // a played evaluator does.
            let opponent = PLAYERS.into_iter().find(|player| *player != viewer);
            let disclosed = match views {
                Some(views) => views
                    .get(&viewer)
                    .and_then(|seat| seat.view.deck_context())
                    .zip(opponent)
                    .and_then(|(context, opponent)| context.disclosure(opponent))
                    .and_then(|disclosure| match disclosure {
                        DeckDisclosure::Exact(cards) => Some(cards.as_slice()),
                        DeckDisclosure::Undisclosed { .. } => None,
                    }),
                None => opponent
                    .and_then(|opponent| config.decks.get(&opponent))
                    .map(Vec::as_slice),
            };
            if config.disclose == Disclosure::Disclosed
                && let Some(cards) = disclosed
            {
                evaluator = evaluator.against(CompositionSummary::of_deck(config.pack, cards));
            }
            by_viewer.insert(viewer, evaluator);
        }
        Self { by_viewer }
    }

    fn of(&self, viewer: PlayerId) -> &LinearEvaluator {
        self.by_viewer
            .get(&viewer)
            .unwrap_or_else(|| panic!("{viewer:?} has no encoder"))
    }
}

fn record(
    observe: impl Fn(PlayerId) -> Result<SimulationEvaluationObservation, String>,
    encoders: &Encoders,
    pack: &CardPack,
    decision: (u64, PlayerId),
    report: &mut GameReport,
) -> Result<Range<usize>, String> {
    let (index, actor) = decision;
    let start = report.samples.len();
    for viewer in PLAYERS {
        let observation = observe(viewer)?;
        let turn = observation.view.turn.ordinal;
        report.samples.push(Sample {
            viewer,
            actor,
            turn,
            decision: index,
            slots: encoders.of(viewer).slots(&observation, viewer),
            features: MaterialFeatures::of(pack, &observation, viewer),
            root: None,
            pair: None,
        });
    }
    Ok(start..report.samples.len())
}

/// Writes the search's backed-up root value onto the samples recorded just
/// before it. A search that completed no root candidate leaves them absent:
/// recording a zero there would teach a model that an interrupted search
/// means an even position.
fn attach(
    report: &mut GameReport,
    recorded: Option<Range<usize>>,
    score: Option<SearchScore>,
    completed_depth: u16,
) {
    let Some(range) = recorded else { return };
    let Some(score) = score.filter(|_| completed_depth > 0) else {
        return;
    };
    let value = RootValue {
        score: score.value(),
        completed_depth,
    };
    for sample in &mut report.samples[range] {
        sample.root = Some(value);
    }
}

/// Encodes the widest contrast among the root's candidates onto the samples
/// just recorded.
///
/// Only two positions are forked and encoded however many candidates there
/// were: the one the search played and the one it ranked lowest. A pair is
/// what a ranking gate needs and the cost stays two forks a decision, where
/// keeping every candidate would cost as many as the board offers.
fn attach_pair<P>(
    report: &mut GameReport,
    recorded: Option<Range<usize>>,
    root: &P,
    values: &[(P::Action, SearchScore)],
    encoders: &Encoders,
) where
    P: SearchPosition<Observation = SimulationEvaluationObservation>,
{
    let Some(range) = recorded else { return };
    if values.len() < 2 {
        return;
    }
    let mut ranked: Vec<&(P::Action, SearchScore)> = values.iter().collect();
    ranked.sort_by_key(|(_, score)| std::cmp::Reverse(score.value()));
    if ranked.first().map(|entry| entry.1.value()) == ranked.last().map(|entry| entry.1.value()) {
        return;
    }
    // A spread through the order rather than its two ends. The best and the
    // worst are the easiest comparison a search never has to make; what
    // decides a move is the top against what it nearly chose, and evenly
    // spaced ranks keep both.
    let step = ranked.len().div_ceil(CANDIDATES_KEPT).max(1);
    let picked: Vec<&(P::Action, SearchScore)> = ranked
        .iter()
        .step_by(step)
        .chain(ranked.last())
        .copied()
        .take(CANDIDATES_KEPT)
        .collect();
    let reach = |action: &P::Action| match root.fork_after(action, PAIR_WORK) {
        Ok(SearchTransition::Complete { position, .. }) => Some(position),
        _ => None,
    };
    let reached: Vec<(P, i32)> = picked
        .iter()
        .filter_map(|(action, score)| Some((reach(action)?, score.value())))
        .collect();
    if reached.len() < 2 {
        return;
    }
    for index in range {
        let viewer = report.samples[index].viewer;
        // Candidate values are the deciding seat's, so only the deciding
        // seat's row can use them; the trainer never reads them anywhere
        // else. Writing them on both rows spent 28% of a corpus on bytes
        // nothing read.
        if viewer != report.samples[index].actor {
            continue;
        }
        report.samples[index].pair = Some(CandidatePair {
            entries: reached
                .iter()
                .map(|(position, value)| {
                    (
                        encoders.of(viewer).slots(&position.observe(viewer), viewer),
                        *value,
                    )
                })
                .collect(),
        });
    }
}

/// Counts a searched decision for its seat and says whether to capture it:
/// every `capture_stride`-th searched decision of each seat, so both seats
/// are sampled evenly whatever the order their decisions interleave in.
fn take_capture(config: &GameConfig<'_>, report: &mut GameReport, actor: PlayerId) -> bool {
    let seat = usize::from(actor != PlayerId(1));
    let count = report.searched_by[seat];
    report.searched_by[seat] = count + 1;
    count.is_multiple_of(config.capture_stride.max(1))
}

/// The value an ensemble search backed up at its root: the best candidate's
/// mean over the sampled worlds. A comparison with no completed candidate
/// has no root value.
fn belief_root(
    searched: &BeliefSearchReport<vizier_magic::SimulationDecision>,
) -> Option<SearchScore> {
    let samples = i64::try_from(searched.samples)
        .ok()
        .filter(|count| *count > 0)?;
    let best = searched
        .candidates
        .iter()
        .map(|candidate| candidate.score_sum / samples)
        .max()?;
    Some(SearchScore::heuristic(i32::try_from(best).unwrap_or(0)))
}

/// Plays one game to its end or to the decision budget.
pub fn play<A: SeatEvaluator, B: SeatEvaluator>(
    config: &GameConfig<'_>,
    seat_one: &A,
    seat_two: &B,
) -> GameReport {
    // A game that panics is that game's failure, reported like any other
    // with the deck pair and seed that replay it. Left to unwind, it took a
    // worker down and, when the batch joined its threads, every result the
    // batch had.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        play_game(config, seat_one, seat_two)
    }))
    .unwrap_or_else(|payload| GameReport {
        error: Some(format!(
            "panic: {}",
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default()
        )),
        ..GameReport::default()
    })
}

fn play_game<A: SeatEvaluator, B: SeatEvaluator>(
    config: &GameConfig<'_>,
    seat_one: &A,
    seat_two: &B,
) -> GameReport {
    let mut report = GameReport::default();
    let mut live = match setup(config) {
        Ok(engine) => engine,
        Err(error) => {
            report.error = Some(error);
            return report;
        }
    };
    // One encoders a seat, each told what the *other* seat is playing. The
    // composition families describe the opponent, so a single encoders shared
    // between viewers would hand each of them the wrong deck.
    // A seat that plays from its view is told a list only as its view is.
    let mut stable: BTreeMap<PlayerId, Seat> = BTreeMap::new();
    if views(config) {
        for player in PLAYERS {
            match capture_view(
                &live,
                config.pack,
                player,
                ViewerProjection::for_player_view(player, 1),
            ) {
                Ok(view) => {
                    stable.insert(player, view);
                }
                Err(error) => {
                    report.error = Some(error);
                    return report;
                }
            }
        }
    }
    let encoders = Encoders::new(config, views(config).then_some(&stable));
    // One memo for the game's searches: each reads much of the tree the
    // last one did.
    let memo = vizier_magic::bot_search::SearchMemo::default();
    let deadline = Instant::now();
    for index in 0..config.max_decisions {
        let view = live.project(PlayerId(1));
        if let Some(terminal) = view.terminal {
            report.outcome = Some(match terminal.winners.first() {
                Some(winner) => Outcome::Win(*winner),
                None => Outcome::Draw,
            });
            report.turns = view.turn.ordinal;
            return report;
        }
        report.turns = view.turn.ordinal;
        if view.turn.ordinal > config.max_turns {
            report.outcome = Some(Outcome::Standoff);
            return report;
        }
        if deadline.elapsed().as_secs_f64() > config.max_seconds {
            report.outcome = Some(Outcome::Unfinished);
            return report;
        }
        if config.trace {
            // The priority grant and the combat stage are on the line
            // because a game that stops advancing looks exactly like a game
            // that is advancing without them: one batch spent 2,800
            // decisions passing priority in one combat damage step, and only
            // the grant identity showed that the step was reopening.
            println!(
                "  decision {index} turn {} {:?}/{:?} life {:?} hands {:?} board {} \
                 priority {:?}/{:?} grant {} combat {:?} search {:.1}s",
                view.turn.ordinal,
                view.turn.phase,
                view.turn.step,
                view.players.iter().map(|p| p.life).collect::<Vec<_>>(),
                view.players.iter().map(|p| p.hand_size).collect::<Vec<_>>(),
                view.battlefield.len(),
                view.priority.holder,
                view.priority.cause,
                view.priority.grant_id,
                view.combat.as_ref().map(|combat| combat.stage),
                report.search.as_secs_f64()
            );
        }
        if let Err(error) = step(
            config,
            (seat_one, seat_two),
            (&mut live, &mut stable),
            (index, &encoders, &memo),
            &mut report,
        ) {
            super::faults::write_failed_decision(
                &live,
                (&game_label(config), config.seed, index),
                &error,
            );
            report.error = Some(error);
            return report;
        }
    }
    report.outcome = Some(Outcome::Unfinished);
    report
}

/// One decision: search it from the actor's checkpoint and dispatch it.
fn step<A: SeatEvaluator, B: SeatEvaluator>(
    config: &GameConfig<'_>,
    seats: (&A, &B),
    live: (&mut MagicEngine, &mut BTreeMap<PlayerId, Seat>),
    context: (u64, &Encoders, &vizier_magic::bot_search::SearchMemo),
    report: &mut GameReport,
) -> Result<(), String> {
    let (engine, stable) = live;
    let (index, encoders, memo) = context;
    let started_all = Instant::now();
    let actor = engine.semantic_actor();
    if views(config) {
        return view_step(config, seats, (engine, stable), (index, encoders), report);
    }
    let mut recorded = None;
    // A position is recorded where a search runs, and not before. Most
    // decisions in a game are a forced pass that is taken without searching:
    // one trace spent 366 of its 442 decisions that way. Capturing those
    // would fill four rows in five with a position that carries no value of
    // its own, which is most of the gradient stage A exists to supply.
    // Whether this seat's turn to be captured has come is decided where a
    // search actually runs, by `take_capture`.
    let capturing = config.capture;
    // `VIZIER_FRESH_MEMO` gives each search a memo of its own, as a search
    // from a player view has, to measure what sharing one buys.
    let root = engine.omniscient_search_root();
    let root = if std::env::var_os("VIZIER_FRESH_MEMO").is_some() {
        root
    } else {
        root.sharing_memo(seat_memo(memo, actor))
    };
    // `VIZIER_LEARN_HORIZON=steps` counts the horizon in game steps again.
    let seat = usize::from(actor != PlayerId(1));
    config.set_quiet_width(seat);
    let root = if config.quick_order(seat) {
        root.with_quick_order()
    } else {
        root
    };
    let root = if config.decision_horizon(seat) {
        root.with_decision_horizon()
    } else {
        root
    };
    // With one legal decision the search can only return that decision,
    // so taking it is the same play for a fraction of the cost. Most
    // decisions in a game are a forced pass: one trace spent 366 of its
    // 442 decisions passing, each after a full search of the subtree
    // below it.
    if let Some(decision) = only_decision(&root, config.limits.actions_per_node)? {
        report.forced += 1;
        return dispatch(engine, (actor, None), index, decision, config, report);
    }
    if capturing && take_capture(config, report, actor) {
        recorded = Some(record(
            |viewer| Ok(engine.evaluation_observation(viewer)),
            encoders,
            config.pack,
            (index, actor),
            report,
        )?);
    }
    let searched = if actor == PlayerId(1) {
        vizier_magic::bot_search::minimax(&root, seats.0, actor, config.limits_for(actor))
    } else {
        vizier_magic::bot_search::minimax(&root, seats.1, actor, config.limits_for(actor))
    }
    .map_err(|error| {
        let view = engine.project(actor);
        format!(
            "{error} at turn {} {:?}/{:?} board {} (decision {index})",
            view.turn.ordinal,
            view.turn.phase,
            view.turn.step,
            view.battlefield.len()
        )
    })?;
    report.search += Instant::now().duration_since(started_all);
    report.evaluations += searched.stats.evaluations;
    report.interrupted += u64::from(searched.interrupted);
    super::faults::write_position(
        engine,
        (index, actor),
        (searched.stats.nodes, searched.completed_depth),
        started_all.elapsed(),
    );
    keep_if_hard(
        engine,
        config,
        (index, actor),
        (
            searched.stats.nodes,
            searched.completed_depth,
            searched.interrupted,
        ),
        (started_all.elapsed(), false, config.decision_horizon(seat)),
    );
    attach(
        report,
        recorded.clone(),
        searched.score,
        searched.completed_depth,
    );
    attach_pair(report, recorded, &root, &searched.root_values, encoders);
    let decision = if let Some(decision) = searched.action {
        decision
    } else if let Some(decision) = searched.partial_action {
        report.partial += 1;
        decision
    } else {
        report.fallbacks += 1;
        let evaluator: &dyn SearchEvaluator<SimulationEvaluationObservation> =
            if actor == PlayerId(1) {
                seats.0
            } else {
                seats.1
            };
        match static_decision(&root, evaluator, actor, config.limits.actions_per_node) {
            Some(decision) => decision,
            None => first_decision(&root, config.limits.actions_per_node)?,
        }
    };
    dispatch(engine, (actor, None), index, decision, config, report)
}

/// One decision searched from the actor's player view: the worlds its view
/// admits, the lists it discloses, and the steps of a decision it has begun.
fn view_step<A: SeatEvaluator, B: SeatEvaluator>(
    config: &GameConfig<'_>,
    seats: (&A, &B),
    live: (&mut MagicEngine, &mut BTreeMap<PlayerId, Seat>),
    context: (u64, &Encoders),
    report: &mut GameReport,
) -> Result<(), String> {
    let (engine, stable) = live;
    let (index, encoders) = context;
    let actor = engine.semantic_actor();
    // The only decision the rules allow is taken without a search, as the
    // omniscient search takes it: the host would refuse any other.
    if let Some(decision) = only_decision(
        &engine.omniscient_search_root(),
        config.limits.actions_per_node,
    )? {
        report.forced += 1;
        return dispatch(engine, (actor, None), index, decision, config, report);
    }
    // The actor is shown its view as the decision stands, a decision it or
    // another player has begun included, and searches from that alone: no
    // step is replayed from an earlier view, whose handles are its own.
    // A searched decision's cost includes building the view it reads.
    let started = Instant::now();
    let epoch = index.checked_add(2).ok_or("view epoch")?;
    // `VIZIER_SHARE_MEMO` keeps a seat's projection, as a client connection
    // keeps its handles, and a memo its searches share.
    let sharing = std::env::var_os("VIZIER_SHARE_MEMO").is_some();
    let previous_world = recapture(engine, config.pack, stable, (actor, epoch, sharing))?;
    let pending = stable
        .get(&actor)
        .is_some_and(|seat| seat.view.decision_parent().is_some());
    let seat = usize::from(actor != PlayerId(1));
    let (searched, carried, cursor) = &mut report.carried[seat];
    if *searched > 0 && !reveals_since(engine, actor, *cursor) {
        *carried += 1;
    }
    *searched += 1;
    *cursor = engine.batches().len();
    let mut recorded = None;
    let capturing = config.capture && !pending && take_capture(config, report, actor);
    if capturing {
        for player in PLAYERS.into_iter().filter(|player| *player != actor) {
            recapture(engine, config.pack, stable, (player, epoch, sharing))?;
        }
    }
    let known = &stable
        .get(&actor)
        .ok_or_else(|| format!("no view for {actor:?}"))?
        .view;
    if config.trace {
        trace_hand(config, engine, actor);
    }
    let mut seed = [0_u8; 32];
    seed[..8].copy_from_slice(&config.seed.to_le_bytes());
    // `VIZIER_VIEW_FIXED_SEED` samples every decision's world from one seed
    // a game, to measure what worlds that agree between decisions would let
    // a game-wide memo reuse.
    if std::env::var_os("VIZIER_VIEW_FIXED_SEED").is_none() && !sharing {
        seed[8..16].copy_from_slice(&index.to_le_bytes());
    }
    // The lists the search deals hidden cards from are the ones the view
    // discloses, never the harness's.
    let decks = known
        .deck_context()
        .ok_or("view: no deck context")?
        .declared()
        .map_err(|error| format!("view decks: {error:?}"))?;
    let source = super::worlds::CarriedSource {
        decks: &decks,
        carried: std::cell::RefCell::new(
            previous_world.filter(|_| std::env::var_os("VIZIER_CARRY_WORLDS").is_some()),
        ),
        reused: std::cell::Cell::new(false),
    };
    let mut request = known
        .recipient()
        .search_request(&source, &[], config.worlds, seed);
    let request_horizon = config.decision_horizon(usize::from(actor != PlayerId(1)));
    request.decision_horizon = request_horizon;
    request.quick_order = config.quick_order(usize::from(actor != PlayerId(1)));
    config.set_quiet_width(usize::from(actor != PlayerId(1)));
    let memo = stable
        .get(&actor)
        .map(|seat| std::sync::Arc::clone(&seat.memo))
        .ok_or("no view")?;
    request.memo = sharing.then_some(&memo);
    if capturing {
        recorded = Some(record(
            |viewer| {
                stable
                    .get(&viewer)
                    .ok_or_else(|| format!("no view for {viewer:?}"))?
                    .view
                    .evaluation_observation()
                    .map_err(|error| format!("view evaluation: {error:?}"))
            },
            encoders,
            config.pack,
            (index, actor),
            report,
        )?);
    }
    let mut table = vizier_magic::bot_search::ProofTable::default();
    let searched = if actor == PlayerId(1) {
        vizier_magic::semantic_belief_search_evaluated(
            config.pack,
            &request,
            config.limits_for(actor),
            &mut table,
            seats.0,
        )
    } else {
        vizier_magic::semantic_belief_search_evaluated(
            config.pack,
            &request,
            config.limits_for(actor),
            &mut table,
            seats.1,
        )
    };
    let searched = searched.map_err(|error| {
        let view = engine.project(actor);
        format!(
            "{error} at turn {} {:?}/{:?} board {} (decision {index})",
            view.turn.ordinal,
            view.turn.phase,
            view.turn.step,
            view.battlefield.len()
        )
    })?;
    report.search += started.elapsed();
    super::faults::write_position(
        engine,
        (index, actor),
        (searched.stats.nodes, searched.completed_depth),
        started.elapsed(),
    );
    keep_if_hard(
        engine,
        config,
        (index, actor),
        (
            searched.stats.nodes,
            searched.completed_depth,
            searched.interrupted,
        ),
        (started.elapsed(), true, request_horizon),
    );
    report.evaluations += searched.stats.evaluations;
    report.interrupted += u64::from(searched.interrupted);
    attach(
        report,
        recorded,
        belief_root(&searched),
        searched.completed_depth,
    );
    // A search that completed no candidate falls back as the live search
    // does, to one static evaluation of each.
    if source.reused.get() {
        report.worlds_reused += 1;
    }
    let next_world = source.carried.into_inner();
    let decision = match (searched.action, searched.static_action) {
        (Some(decision), _) => decision,
        (None, Some(decision)) => {
            report.fallbacks += 1;
            decision
        }
        (None, None) => {
            return Err(format!(
                "search: no action (depth {}, {} candidates, {} excluded, interrupted {}, \
                 no progress {}, {} nodes)",
                searched.completed_depth,
                searched.candidates.len(),
                searched.excluded_actions.len(),
                searched.interrupted,
                searched.no_progress,
                searched.stats.nodes
            ));
        }
    };
    if config.trace {
        let kinds: Vec<String> = decision
            .steps
            .iter()
            .map(|action| {
                let text = format!("{:?}", action.kind);
                text.split(['(', ' ', '{']).next().unwrap_or("?").to_owned()
            })
            .collect();
        println!(
            "    actor {:?} chose {kinds:?} of {} candidates (depth {}, interrupted {}, nodes {})",
            actor,
            searched.candidates.len(),
            searched.completed_depth,
            searched.interrupted,
            searched.stats.nodes
        );
    }
    let seat = stable
        .get_mut(&actor)
        .ok_or_else(|| format!("no view for {actor:?}"))?;
    seat.carried = next_world;
    dispatch(
        engine,
        (actor, Some(&mut seat.projection)),
        index,
        decision,
        config,
        report,
    )
}

/// The one decision a position offers, when it offers exactly one.
fn only_decision(
    root: &vizier_magic::bot_search::DecisionPosition,
    limit: usize,
) -> Result<Option<vizier_magic::SimulationDecision>, String> {
    use vizier_magic::bot_search::SearchPosition;
    let actions = root
        .legal_actions(limit)
        .map_err(|error| format!("enumeration: {error:?}"))?;
    // A truncated set may hide a second decision, so only an exhaustive
    // single answer is forced.
    Ok(
        (actions.actions.len() == 1 && actions.complete && actions.enumeration_complete)
            .then(|| actions.actions.into_iter().next())
            .flatten(),
    )
}

/// The decision the enumeration would try first, used when the search
/// completed no candidate inside its budget.
/// The best candidate by one static evaluation each, for a decision where
/// the search reached none at all.
///
/// A search that could not complete even its first candidate within its
/// budget has nothing to say, and the first enumerated decision is the
/// empty attack or the empty block wherever combat is on offer. Forking each
/// candidate once and scoring the position it reaches costs a few hundred
/// transitions against the thousands the failed search spent, and it at
/// least sees the damage a declaration commits. Ties go to the first, which
/// is how the search breaks them.
fn static_decision(
    root: &vizier_magic::bot_search::DecisionPosition,
    evaluator: &dyn SearchEvaluator<SimulationEvaluationObservation>,
    actor: PlayerId,
    limit: usize,
) -> Option<vizier_magic::SimulationDecision> {
    let actions = root.legal_actions(limit).ok()?.actions;
    let mut best: Option<(SearchScore, vizier_magic::SimulationDecision)> = None;
    for action in actions {
        let Ok(SearchTransition::Complete { position, .. }) = root.fork_after(&action, PAIR_WORK)
        else {
            continue;
        };
        let score = evaluator.evaluate(&position.observe(actor), actor);
        if best.as_ref().is_none_or(|(held, _)| score > *held) {
            best = Some((score, action));
        }
    }
    best.map(|(_, action)| action)
}

fn first_decision(
    root: &vizier_magic::bot_search::DecisionPosition,
    limit: usize,
) -> Result<vizier_magic::SimulationDecision, String> {
    use vizier_magic::bot_search::SearchPosition;
    root.legal_actions(limit)
        .map_err(|error| format!("fallback enumeration: {error:?}"))?
        .actions
        .into_iter()
        .next()
        .ok_or_else(|| "fallback enumeration: no legal decision".to_owned())
}

/// What an outcome was, for a harness error that has to name it. The debug
/// form of a pending decision is pages long and the variant is the fact.
fn outcome_name(outcome: &MagicOutcome) -> String {
    match outcome {
        MagicOutcome::Rejected(rejection) => format!("rejected {rejection:?}"),
        MagicOutcome::Faulted(fault) => format!("faulted {fault:?}"),
        MagicOutcome::WorkYield(_) => "work yield".to_owned(),
        MagicOutcome::DecisionAborted => "cancelled".to_owned(),
        other => format!("suspended {}", {
            let text = format!("{other:?}");
            text.split(['(', ' ', '{']).next().unwrap_or("?").to_owned()
        }),
    }
}

/// Carries one decision out in the live game, step by step.
/// A seat that plays from its view names the view's handles, and its steps
/// bind through the projection that issued them; the omniscient search
/// names the live game's own.
fn dispatch(
    engine: &mut MagicEngine,
    (actor, mut projection): (PlayerId, Option<&mut ViewerProjection>),
    index: u64,
    decision: vizier_magic::SimulationDecision,
    config: &GameConfig<'_>,
    report: &mut GameReport,
) -> Result<(), String> {
    if config.trace {
        let kinds: Vec<String> = decision
            .steps
            .iter()
            .map(|action| {
                let text = format!("{:?}", action.kind);
                text.split(['(', ' ', '{']).next().unwrap_or("?").to_owned()
            })
            .collect();
        println!("    actor {actor:?} plays {kinds:?}");
    }
    for (offset, action) in decision.steps.into_iter().enumerate() {
        let offset = u64::try_from(offset).unwrap_or(0);
        let identity = (
            ActorId(u64::from(actor.0)),
            ClientCommandId(100_000 + index * 64 + offset),
        );
        let (meta, command) = match projection.as_deref_mut() {
            Some(projection) => {
                engine.player_view_dispatch(projection, &action, identity.0, identity.1)
            }
            None => engine.semantic_dispatch(&action, identity.0, identity.1),
        }
        .map_err(|error| format!("dispatch: {error:?}"))?;
        // A step of a decision may legitimately suspend: a cast awaits its
        // payment and the steps that follow answer it. The four outcomes
        // below cannot be answered by a later step and leave the state where
        // it was, and checking only for a rejection let two of them through
        // silently. A game then passed priority in one combat damage step
        // until its decision budget ran out: 2,800 decisions on one
        // unchanging priority grant, reported as an unfinished game rather
        // than as the engine boundary it was.
        let outcome = engine.submit(meta, command);
        if let refused @ (MagicOutcome::Rejected(_)
        | MagicOutcome::Faulted(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)) = outcome
        {
            let view = engine.project(actor);
            return Err(format!(
                "live refused {:?}: {} at turn {} {:?}/{:?} board {} (decision {index})",
                action.kind,
                outcome_name(&refused),
                view.turn.ordinal,
                view.turn.phase,
                view.turn.step,
                view.battlefield.len()
            ));
        }
    }
    report.decisions += 1;
    Ok(())
}

#[cfg(test)]
#[path = "learn_game_tests.rs"]
mod tests;
