//! Decks, engines and a table that plays heuristic bots against each other.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

use magic_table_proto::{
    DecisionAnswer, DecisionPrompt, ObjHandle, PromptSpec, RedactedEvent, SeatId, SeatObservation,
    StackItemKind,
};
use vizier_content_magic::content_parts::{load_pack_cards, supported_playtest_pack};
use vizier_core::{CardDefId, CheckedI64, MatchId, PlayerId};
use vizier_magic::state::{PlayerTopology, SeatId as EngineSeat, TopologyDescriptor, ZoneKind};
use vizier_magic::{CardPack, ExecutionMode, MagicEngine};
use vizier_table::heuristic::HeuristicBot;
use vizier_table::session::{TableOptions, TableRejection, TableSession, TableStep};

pub type Deck = &'static [(u32, &'static str)];

pub const RED_GREEN: Deck = &[
    (14, "Mountain"),
    (10, "Forest"),
    (4, "Windswept Heath"),
    (4, "Llanowar Elves"),
    (4, "Grizzly Bears"),
    (4, "Boggart Brute"),
    (4, "Giant Spider"),
    (4, "Lightning Bolt"),
    (4, "Giant Growth"),
    (4, "Lightning Greaves"),
    (4, "Ornithopter"),
];
pub const WHITE_RED: Deck = &[
    (14, "Plains"),
    (10, "Mountain"),
    (4, "Savannah Lions"),
    (4, "Mother of Runes"),
    (4, "White Knight"),
    (4, "Charismatic Conqueror"),
    (4, "Wall of Omens"),
    (4, "Mirran Crusader"),
    (4, "Serra Angel"),
    (4, "Swords to Plowshares"),
    (4, "Lightning Bolt"),
];
pub const BLUE_BLACK: Deck = &[
    (12, "Island"),
    (12, "Swamp"),
    (4, "Typhoid Rats"),
    (4, "Blood Artist"),
    (4, "Butcher Ghoul"),
    (4, "Vampire Nighthawk"),
    (4, "Valley Floodcaller"),
    (4, "Counterspell"),
    (4, "Innocent Blood"),
    (4, "Think Twice"),
    (4, "Treasure Cruise"),
];

/// Burn with madness: a seat can start to cast a discarded card and then give
/// it up, and another seat is next to act.
pub const MADNESS: Deck = &[
    (18, "Mountain"),
    (2, "Faithless Looting"),
    (4, "Fiery Temper"),
    (4, "Fireblast"),
    (4, "Grab the Prize"),
    (4, "Guttersnipe"),
    (4, "Highway Robbery"),
    (4, "Lava Dart"),
    (4, "Lightning Bolt"),
    (4, "Masked Meower"),
    (4, "Sneaky Snacker"),
    (4, "Voldaren Epicure"),
];

/// Permanents that go for their own effects, and creatures that die.
pub const SACRIFICE: Deck = &[
    (16, "Swamp"),
    (8, "Mountain"),
    (8, "Nihil Spellbomb"),
    (8, "Butcher Ghoul"),
    (4, "Mogg Fanatic"),
    (8, "Lightning Bolt"),
    (8, "Typhoid Rats"),
];

/// Ends the game of a big table in few turns.
pub const BURN: Deck = &[(24, "Mountain"), (36, "Lightning Bolt")];

/// More answers than any of these games needs. A test that gets here fails.
pub const TOO_MANY_ANSWERS: usize = 6_000;

pub fn pack() -> &'static CardPack {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    PACK.get_or_init(|| CardPack::supported_playtest().expect("playtest pack"))
}

/// A pack with the cards of `decks` and nothing else that has a name.
pub fn match_pack(decks: &[Deck]) -> CardPack {
    let names: BTreeSet<&str> = decks
        .iter()
        .copied()
        .flatten()
        .map(|&(_, name)| name)
        .collect();
    let oracles: Vec<&str> = names
        .into_iter()
        .map(|name| {
            let id = pack().id_for_name(name).expect("card");
            pack().get(id).expect("card").oracle_id.as_str()
        })
        .collect();
    let path = supported_playtest_pack();
    let content = load_pack_cards(Path::new(&path), &oracles).expect("match cards");
    CardPack::from_parts(content).expect("match pack")
}

fn shuffled(pack: &CardPack, deck: Deck, mut seed: u64) -> Vec<CardDefId> {
    let mut cards: Vec<_> = deck
        .iter()
        .flat_map(|&(count, name)| {
            let id = pack.id_for_name(name).expect("card");
            (0..count).map(move |_| id)
        })
        .collect();
    for last in (1..cards.len()).rev() {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let other = usize::try_from((seed >> 33) % (last as u64 + 1)).expect("index");
        cards.swap(last, other);
    }
    cards
}

pub fn engine(pack: &CardPack, decks: &[Deck], seed: u64) -> MagicEngine {
    let libraries: Vec<u64> = (0..decks.len() as u64)
        .map(|seat| seed ^ (seat << 40))
        .collect();
    engine_with_seeds(pack, decks, seed, &libraries)
}

/// An engine whose libraries each have an order of their own.
pub fn engine_with_seeds(
    pack: &CardPack,
    decks: &[Deck],
    seed: u64,
    libraries: &[u64],
) -> MagicEngine {
    let players = (1..).map(PlayerId).zip(decks);
    let topology = TopologyDescriptor {
        players: players
            .clone()
            .map(|(player, _)| PlayerTopology {
                seat: EngineSeat(player.0 - 1),
                player,
                starting_life: CheckedI64::from(20),
            })
            .collect(),
        teams: Vec::new(),
        active_player: PlayerId(1),
        enabled_shared_zones: BTreeSet::from([
            ZoneKind::Battlefield,
            ZoneKind::Exile,
            ZoneKind::Command,
        ]),
    };
    let libraries = players
        .zip(libraries)
        .map(|((player, deck), &order)| (player, shuffled(pack, deck, order)))
        .collect();
    let mut match_id = *b"table-test-00000";
    match_id[8..].copy_from_slice(&seed.to_le_bytes());
    let mut random = [0; 32];
    random[..8].copy_from_slice(&seed.to_le_bytes());
    let mut engine = MagicEngine::new_complete_with_topology(
        MatchId(match_id),
        random,
        pack.clone(),
        &topology,
        libraries,
        7,
    )
    .expect("engine");
    engine.set_execution_mode(ExecutionMode::Production);
    engine
}

/// The handles of all that an observation shows outside the stack, or tells of
/// what is gone.
fn places_of(view: &SeatObservation) -> BTreeSet<ObjHandle> {
    let zones = view.players.iter().flat_map(|player| {
        player
            .battlefield
            .iter()
            .map(|permanent| permanent.handle)
            .chain(
                player
                    .hand
                    .iter()
                    .flatten()
                    .chain(&player.graveyard)
                    .chain(&player.exile)
                    .chain(&player.command)
                    .map(|card| card.handle),
            )
    });
    let gone = view.lki_objects.iter().map(|object| object.handle);
    zones.chain(gone).collect()
}

/// A game between heuristic bots, one answer at a time.
pub struct Table {
    pub engine: MagicEngine,
    pub session: TableSession,
    pub step: TableStep,
    pub bots: Vec<HeuristicBot>,
    /// What each seat was sent since its bot was last asked.
    pub inbox: BTreeMap<SeatId, Vec<RedactedEvent>>,
    pub answers: Vec<DecisionAnswer>,
    pub rejections: Vec<TableRejection>,
}

impl Table {
    pub fn new(engine: MagicEngine, seed: u64, options: TableOptions) -> Self {
        let mut session = TableSession::new("game", &engine, options).expect("session");
        let step = session.observe(&engine).expect("first step");
        let bots = (0..u64::from(session.seats()))
            .map(|seat| HeuristicBot::new(seed ^ (seat << 32)))
            .collect();
        Self {
            engine,
            session,
            step,
            bots,
            inbox: BTreeMap::new(),
            answers: Vec::new(),
            rejections: Vec::new(),
        }
    }

    pub fn prompt(&self) -> &DecisionPrompt {
        self.step.prompts.first().expect("an open prompt")
    }

    /// The answer of the bot that is asked.
    pub fn ask(&mut self) -> (SeatId, DecisionAnswer) {
        let prompt = self.step.prompts.first().expect("an open prompt");
        let seat = prompt.controller_seat;
        let view = &self.step.seat_views[&seat].observation;
        let events = self.inbox.remove(&seat).unwrap_or_default();
        let bot = &mut self.bots[usize::from(seat.0)];
        (seat, bot.choose(seat, Some(view), &events, prompt))
    }

    /// Gives an answer to the engine. A rejected one goes back to the bot and
    /// leaves the prompt open.
    pub fn submit(&mut self, seat: SeatId, answer: &DecisionAnswer) -> bool {
        self.answers.push(answer.clone());
        let refusal = match self.session.decode(&self.engine, seat, answer) {
            Ok(command) => {
                let outcome = self.engine.submit(command.meta, command.command);
                self.session.refusal(&outcome)
            }
            Err(refusal) => Some(refusal),
        };
        let Some(refusal) = refusal else {
            return true;
        };
        self.bots[usize::from(seat.0)].rejected(&self.step.prompts[0], answer);
        self.rejections.push(refusal);
        false
    }

    pub fn observe(&mut self) {
        self.step = self.session.observe(&self.engine).expect("step");
        for prompt in &self.step.prompts {
            let asked = prompt.controller_seat;
            assert!(
                !self.step.silent_seats.contains(&asked),
                "seat {asked:?} is asked and not told"
            );
            if let PromptSpec::PayMana {
                can_confirm_auto, ..
            } = prompt.spec
            {
                let stuck = prompt.can_cancel && !can_confirm_auto;
                assert_eq!(prompt.cancel_only, stuck, "{prompt:?}");
            }
        }
        self.check_stacks();
        for (&seat, view) in &self.step.seat_views {
            self.inbox
                .entry(seat)
                .or_default()
                .extend(view.events.iter().cloned());
        }
    }

    /// An ability names where it comes from, and whoever is told its source
    /// finds it in the observation. A spectator is told no more than anyone.
    fn check_stacks(&self) {
        let seats = || self.step.seat_views.values();
        for view in seats().chain(self.step.public_view.as_deref()) {
            let sources = places_of(&view.observation);
            for item in &view.observation.stack {
                match item.source_handle {
                    Some(source) => assert!(sources.contains(&source), "{item:?}"),
                    None => assert!(
                        item.kind == StackItemKind::Spell || item.card.is_none(),
                        "{item:?} names its source and has no handle for it"
                    ),
                }
            }
        }
        // A silent seat still sees the stack as it was.
        let public = self.step.public_view.as_ref();
        let Some(public) = public.filter(|_| self.step.silent_seats.is_empty()) else {
            return;
        };
        for (at, item) in public.observation.stack.iter().enumerate() {
            for view in seats().filter(|_| item.card.is_some()) {
                assert_eq!(view.observation.stack[at].card, item.card);
            }
        }
    }

    pub fn advance(&mut self) {
        let (seat, answer) = self.ask();
        if self.submit(seat, &answer) {
            self.observe();
        }
    }

    pub fn play(&mut self) {
        while !self.step.finished {
            assert!(self.answers.len() < TOO_MANY_ANSWERS, "the game has no end");
            self.advance();
        }
    }
}
