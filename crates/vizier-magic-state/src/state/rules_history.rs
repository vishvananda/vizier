//! What the rules read of what has happened in a game.
//!
//! Some rules read the past rather than the present: "if this creature dealt
//! damage to an opponent this turn", "for each creature that died this turn",
//! "the last card you drew this turn". Each such fact is recorded in the state
//! as it happens, so a position reads the same whatever event history it
//! carries -- a search carries none -- and the rules key covers it as it covers
//! everything else. The history is concise: a fact of the turn lasts until the
//! turn ends, a fact of the game is recorded once, and a fact that names an
//! object no longer names it once the object has gone, unless the rules read it
//! through the object's snapshot.

#![forbid(clippy::wildcard_enum_match_arm)]
use smallvec::SmallVec;
use std::ops::Index;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use vizier_core::PlayerId;
use vizier_rules::PairAct;

use super::{FlowId, GameInt, HistoryMove, ObjectReference, PlayerTally, TurnId, ZoneTransition};

const HISTORY_CHUNK_SIZE: usize = 4;

static NEXT_HISTORY_VERSION: AtomicU64 = AtomicU64::new(1);

#[inline]
fn next_history_version() -> u64 {
    NEXT_HISTORY_VERSION.fetch_add(1, Ordering::Relaxed)
}

type HistoryChunk<R, T, F> = Arc<SmallVec<[HistoryFact<R, T, F>; HISTORY_CHUNK_SIZE]>>;

/// Chunked copy-on-write sequence of [`HistoryFact`] entries so cloning or
/// dropping `GameInstanceState` without mutating history is a single `Arc`
/// refcount operation, and appending facts never clones prior pages.
#[derive(Debug, Clone)]
pub struct HistoryFacts<R = ObjectReference, T = TurnId, F = FlowId> {
    chunks: Option<Arc<Vec<HistoryChunk<R, T, F>>>>,
    len: usize,
    version: u64,
}

impl<R, T, F> Default for HistoryFacts<R, T, F> {
    #[inline]
    fn default() -> Self {
        Self {
            chunks: None,
            len: 0,
            version: 0,
        }
    }
}

impl<R: PartialEq, T: PartialEq, F: PartialEq> PartialEq for HistoryFacts<R, T, F> {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        match (&self.chunks, &other.chunks) {
            (None, None) => return true,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => return true,
            (Some(a), Some(b))
                if a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(ca, cb)| Arc::ptr_eq(ca, cb) || ca == cb) =>
            {
                return true;
            }
            _ => {}
        }
        self.iter().eq(other.iter())
    }
}

impl<R: Eq, T: Eq, F: Eq> Eq for HistoryFacts<R, T, F> {}

impl<R, T, F> From<Vec<HistoryFact<R, T, F>>> for HistoryFacts<R, T, F> {
    fn from(values: Vec<HistoryFact<R, T, F>>) -> Self {
        let len = values.len();
        if len == 0 {
            return Self::default();
        }
        let mut chunks = Vec::with_capacity(len.div_ceil(HISTORY_CHUNK_SIZE));
        let mut iter = values.into_iter();
        loop {
            let mut chunk: SmallVec<[HistoryFact<R, T, F>; HISTORY_CHUNK_SIZE]> = SmallVec::new();
            for _ in 0..HISTORY_CHUNK_SIZE {
                let Some(item) = iter.next() else {
                    break;
                };
                chunk.push(item);
            }
            if chunk.is_empty() {
                break;
            }
            chunks.push(Arc::new(chunk));
        }
        Self {
            chunks: Some(Arc::new(chunks)),
            len,
            version: next_history_version(),
        }
    }
}

impl<R, T, F> HistoryFacts<R, T, F> {
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self {
            chunks: None,
            len: 0,
            version: 0,
        }
    }

    #[inline]
    fn chunks_slice(&self) -> &[HistoryChunk<R, T, F>] {
        self.chunks.as_deref().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    #[inline]
    pub const fn version(&self) -> u64 {
        self.version
    }

    #[must_use]
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    #[inline]
    pub fn first(&self) -> Option<&HistoryFact<R, T, F>> {
        self.chunks_slice().first()?.first()
    }

    #[must_use]
    #[inline]
    pub fn get(&self, index: usize) -> Option<&HistoryFact<R, T, F>> {
        if index >= self.len {
            return None;
        }
        let mut rem = index;
        for chunk in self.chunks_slice() {
            if rem < chunk.len() {
                return Some(&chunk[rem]);
            }
            rem -= chunk.len();
        }
        None
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &HistoryFact<R, T, F>> + Clone {
        self.chunks_slice().iter().flat_map(|chunk| chunk.iter())
    }

    #[must_use]
    pub fn shares_storage(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        match (&self.chunks, &other.chunks) {
            (None, None) => true,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => true,
            (Some(a), Some(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(ca, cb)| Arc::ptr_eq(ca, cb))
            }
            _ => false,
        }
    }
}

impl<R: Clone, T: Clone, F: Clone> HistoryFacts<R, T, F> {
    #[must_use]
    pub fn to_vec(&self) -> Vec<HistoryFact<R, T, F>> {
        let mut out = Vec::with_capacity(self.len);
        for chunk in self.chunks_slice() {
            out.extend_from_slice(chunk);
        }
        out
    }

    #[inline]
    pub fn push(&mut self, value: HistoryFact<R, T, F>) {
        let chunks = Arc::make_mut(self.chunks.get_or_insert_with(|| Arc::new(Vec::new())));
        if chunks
            .last()
            .is_none_or(|chunk| chunk.len() >= HISTORY_CHUNK_SIZE)
        {
            let mut chunk = SmallVec::new();
            chunk.push(value);
            chunks.push(Arc::new(chunk));
        } else {
            Arc::make_mut(chunks.last_mut().expect("non-empty chunks")).push(value);
        }
        self.len += 1;
        self.version = next_history_version();
    }

    pub fn extend<I: IntoIterator<Item = HistoryFact<R, T, F>>>(&mut self, iter: I) {
        for item in iter {
            self.push(item);
        }
    }

    pub fn truncate(&mut self, new_len: usize) {
        if new_len >= self.len {
            return;
        }
        if new_len == 0 {
            self.chunks = None;
            self.len = 0;
            self.version = 0;
            return;
        }
        let chunks = Arc::make_mut(self.chunks.as_mut().expect("non-empty history"));
        let mut drop_count = self.len - new_len;
        while drop_count > 0 {
            let last_len = chunks.last().expect("chunk for truncate").len();
            if drop_count >= last_len {
                chunks.pop();
                drop_count -= last_len;
            } else {
                let keep = last_len - drop_count;
                Arc::make_mut(chunks.last_mut().expect("chunk for truncate")).truncate(keep);
                drop_count = 0;
            }
        }
        self.len = new_len;
        self.version = next_history_version();
    }

    pub fn retain(&mut self, mut predicate: impl FnMut(&HistoryFact<R, T, F>) -> bool) {
        if self.chunks.is_none() {
            return;
        }
        let mut new_len = 0_usize;
        let mut chunk_idx = 0_usize;
        let mut mutated = false;
        while chunk_idx < self.chunks_slice().len() {
            if self.chunks_slice()[chunk_idx].iter().all(&mut predicate) {
                new_len += self.chunks_slice()[chunk_idx].len();
                chunk_idx += 1;
                continue;
            }
            mutated = true;
            let chunks = Arc::make_mut(self.chunks.as_mut().expect("non-empty history"));
            let chunk = Arc::make_mut(&mut chunks[chunk_idx]);
            chunk.retain(|item| predicate(item));
            if chunk.is_empty() {
                chunks.remove(chunk_idx);
            } else {
                new_len += chunk.len();
                chunk_idx += 1;
            }
        }
        self.len = new_len;
        if mutated {
            if new_len == 0 {
                self.chunks = None;
                self.version = 0;
            } else {
                self.version = next_history_version();
            }
        }
    }

    pub fn retain_mut(&mut self, mut predicate: impl FnMut(&mut HistoryFact<R, T, F>) -> bool) {
        let Some(chunks_arc) = self.chunks.as_mut() else {
            return;
        };
        let chunks = Arc::make_mut(chunks_arc);
        let mut new_len = 0_usize;
        let mut chunk_idx = 0_usize;
        while chunk_idx < chunks.len() {
            let chunk = Arc::make_mut(&mut chunks[chunk_idx]);
            chunk.retain_mut(&mut predicate);
            if chunk.is_empty() {
                chunks.remove(chunk_idx);
            } else {
                new_len += chunk.len();
                chunk_idx += 1;
            }
        }
        self.len = new_len;
        if new_len == 0 {
            self.chunks = None;
            self.version = 0;
        } else {
            self.version = next_history_version();
        }
    }

    pub fn remove(&mut self, index: usize) -> HistoryFact<R, T, F> {
        let chunks = Arc::make_mut(
            self.chunks
                .as_mut()
                .expect("history fact index out of bounds for empty history"),
        );
        let mut rem = index;
        for chunk_idx in 0..chunks.len() {
            if rem < chunks[chunk_idx].len() {
                let chunk = Arc::make_mut(&mut chunks[chunk_idx]);
                let removed = chunk.remove(rem);
                if chunk.is_empty() {
                    chunks.remove(chunk_idx);
                }
                self.len -= 1;
                if self.len == 0 {
                    self.chunks = None;
                    self.version = 0;
                } else {
                    self.version = next_history_version();
                }
                return removed;
            }
            rem -= chunks[chunk_idx].len();
        }
        panic!(
            "history fact index {index} out of bounds for len {}",
            self.len
        );
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut HistoryFact<R, T, F>> {
        let slice: &mut [HistoryChunk<R, T, F>] = if let Some(chunks_arc) = self.chunks.as_mut() {
            self.version = next_history_version();
            Arc::make_mut(chunks_arc).as_mut_slice()
        } else {
            &mut []
        };
        slice
            .iter_mut()
            .flat_map(|chunk| Arc::make_mut(chunk).iter_mut())
    }
}

impl<R, T, F> Index<usize> for HistoryFacts<R, T, F> {
    type Output = HistoryFact<R, T, F>;

    #[inline]
    fn index(&self, index: usize) -> &Self::Output {
        self.get(index).expect("history fact index out of bounds")
    }
}

impl<'a, R, T, F> IntoIterator for &'a HistoryFacts<R, T, F> {
    type Item = &'a HistoryFact<R, T, F>;
    type IntoIter = std::iter::FlatMap<
        std::slice::Iter<'a, HistoryChunk<R, T, F>>,
        std::slice::Iter<'a, HistoryFact<R, T, F>>,
        fn(&'a HistoryChunk<R, T, F>) -> std::slice::Iter<'a, HistoryFact<R, T, F>>,
    >;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.chunks_slice().iter().flat_map(|chunk| chunk.iter())
    }
}

/// The bit of a player in a set of players kept as one number. A game has
/// far fewer players than a number has bits.
#[must_use]
pub fn player_bit(player: i64) -> i64 {
    if (0..63).contains(&player) {
        1 << player
    } else {
        0
    }
}

/// The facts of a game's past that its rules read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesHistory<R = ObjectReference, T = TurnId, F = FlowId> {
    pub facts: HistoryFacts<R, T, F>,
}

impl<R, T, F> Default for RulesHistory<R, T, F> {
    fn default() -> Self {
        Self {
            facts: HistoryFacts::new(),
        }
    }
}

/// A turn record of one object, including events that a first-time trigger
/// observes (rule 603.2) and damage a resolving spell asks about (rule 120).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Happening {
    /// It became the target of a spell or ability.
    Targeted,
    /// It became tapped.
    Tapped,
    /// This permanent changed from face down to face up (rule 708.8).
    TurnedFaceUp,
    /// Counters of this kind were put on it.
    CountersPut(super::CounterKindId),
    /// It was declared to attack this player (rule 508.3e).
    AttackedPlayer(vizier_core::PlayerId),
    /// A mill put the card where it is (rule 701.17a).
    Milled,
    /// This player put counters of this kind on it (rule 122.6). It is kept
    /// only for a pack that asks who put counters.
    CountersPutBy {
        player: vizier_core::PlayerId,
        kind: super::CounterKindId,
    },
    /// It was dealt this much excess damage (rule 120.10): one fact for the
    /// object, which holds the sum of the turn. It is kept only for a pack
    /// that asks for the amount.
    ExcessDamaged(u32),
    /// It became the target of a spell or ability that this player
    /// controlled, whoever controlled the permanent then.
    TargetedBy(vizier_core::PlayerId),
    /// The original draw instruction refers to this exact hand incarnation.
    RetainedDraw,
    /// Its owner discarded the card where it is (rule 701.9a).
    Discarded,
    /// Positive damage from a noncombat assignment, however it affected the permanent.
    NoncombatDamaged,
}

/// The largest excess that a code holds.
pub const EXCESS_DAMAGE_LIMIT: u32 = FIRST_EXCESS_CODE - 1;

const FIRST_COUNTER_CODE: u32 = 16;
/// The codes from this one up to those of the excess damage name who targeted.
const FIRST_TARGETER_CODE: u32 = 1 << 28;
/// The codes from this one up to those of the counter actors hold an amount of
/// excess damage.
const FIRST_EXCESS_CODE: u32 = 1 << 29;
/// The codes from this one up to the attacked players name who put counters:
/// the player above the low sixteen bits, which hold the kind.
const FIRST_ACTOR_CODE: u32 = 1 << 30;
/// The codes from this one on name an attacked player.
const FIRST_PLAYER_CODE: u32 = 1 << 31;

impl Happening {
    /// Whether the record stays with the last known information of its object
    /// after that object leaves (rule 608.2h). Each other record is lost.
    #[must_use]
    pub fn outlives_object(self) -> bool {
        match self {
            // "Each player this creature attacked this turn" still asks about
            // an attacker that left. A trigger of damage reads the excess of a
            // creature that the damage destroyed. A damage source is read on
            // the same incarnation.
            Self::AttackedPlayer(_)
            | Self::ExcessDamaged(_)
            | Self::TurnedFaceUp
            | Self::NoncombatDamaged => true,
            // A permission of a Saga can ask who put a lore counter on it
            // after the Saga was sacrificed (rule 714.4).
            Self::CountersPutBy { kind, .. } => kind == crate::counter_kind::LORE_COUNTER,
            Self::Targeted
            | Self::Tapped
            | Self::Milled
            | Self::RetainedDraw
            | Self::Discarded
            | Self::CountersPut(_)
            | Self::TargetedBy(_) => false,
        }
    }

    /// The number that hashes and wire messages carry.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Targeted => 1,
            Self::Tapped => 2,
            Self::Milled => 3,
            Self::RetainedDraw => 11,
            Self::Discarded => 12,
            Self::TurnedFaceUp => 13,
            Self::NoncombatDamaged => 14,
            Self::CountersPut(kind) => FIRST_COUNTER_CODE + kind.0,
            Self::AttackedPlayer(player) => FIRST_PLAYER_CODE + player.0,
            Self::CountersPutBy { player, kind } => FIRST_ACTOR_CODE + (player.0 << 16) + kind.0,
            Self::ExcessDamaged(amount) => FIRST_EXCESS_CODE + amount,
            Self::TargetedBy(player) => FIRST_TARGETER_CODE + player.0,
        }
    }

    /// The happening of a number, if it is one.
    #[must_use]
    pub fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Targeted),
            2 => Some(Self::Tapped),
            3 => Some(Self::Milled),
            11 => Some(Self::RetainedDraw),
            12 => Some(Self::Discarded),
            13 => Some(Self::TurnedFaceUp),
            14 => Some(Self::NoncombatDamaged),
            FIRST_PLAYER_CODE.. => Some(Self::AttackedPlayer(vizier_core::PlayerId(
                code - FIRST_PLAYER_CODE,
            ))),
            FIRST_ACTOR_CODE.. => Some(Self::CountersPutBy {
                player: vizier_core::PlayerId((code - FIRST_ACTOR_CODE) >> 16),
                kind: super::CounterKindId((code - FIRST_ACTOR_CODE) & 0xffff),
            }),
            FIRST_EXCESS_CODE.. => Some(Self::ExcessDamaged(code - FIRST_EXCESS_CODE)),
            FIRST_TARGETER_CODE.. => Some(Self::TargetedBy(vizier_core::PlayerId(
                code - FIRST_TARGETER_CODE,
            ))),
            _ => code
                .checked_sub(FIRST_COUNTER_CODE)
                .map(|kind| Self::CountersPut(super::CounterKindId(kind))),
        }
    }
}

/// One fact, with when it happened and how long it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFact<R = ObjectReference, T = TurnId, F = FlowId> {
    pub flow: F,
    /// The turn it happened in.
    pub turn: T,
    pub span: HistorySpan,
    pub kind: HistoryFactKind<R>,
}

/// How long a fact is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HistorySpan {
    /// Until the turn it happened in ends.
    Turn,
    /// For the rest of the game.
    Game,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryFactKind<R = ObjectReference> {
    /// A permanent became a target of a spell or ability controlled by its controller.
    FriendlyTargeted { object: R },
    /// Something happened to this object this turn, one fact however often.
    Happened { object: R, happening: Happening },
    /// This exact battlefield incarnation entered or changed to this controller this turn.
    PermanentAcquired { permanent: R, controller: PlayerId },
    /// This exact graveyard incarnation was discarded by this player this turn.
    Discarded { player: PlayerId, card: R },
    /// A nonland permanent left the battlefield this turn, regardless of destination.
    NonlandPermanentLeft,
    /// A spell was cast for its warp cost this turn, whether or not it resolved.
    SpellWarped,
    /// Damage dealt (120.3), with the source and object recipient's permanent
    /// types at the damage event. A permanent source keeps its exact
    /// incarnation's last-known reference if it departs during this turn.
    Damage {
        source: Option<R>,
        source_types: u8,
        recipient_types: u8,
        recipient: HistoryRecipient<R>,
        amount: GameInt,
    },
    /// A permanent dealt damage to a player or an object at some point in
    /// the game: one fact however often, while the permanent remains.
    DamagedThisGame {
        source: R,
        recipient: HistoryRecipient<R>,
    },
    /// A creature died (700.4). Its card arrivals are retained while those
    /// exact incarnations remain in the graveyard.
    Died { creature: R, arrivals: Vec<R> },
    /// A permanent departed under this controller, regardless of destination.
    PermanentLeft { controller: PlayerId },
    /// One actual positive gain event, retained until the turn ends even if
    /// life is subsequently lost. Its amount adds no new per-event facts.
    LifeGained { player: PlayerId, amount: GameInt },
    /// Two or more nonland permanents entered under this controller this turn (celebration).
    NonlandPermanentEntered { controller: PlayerId },
    /// A player drew a card (121.1), the `ordinal`th they drew this turn,
    /// counting from one. The card is named while it is in their hand.
    Drew {
        player: PlayerId,
        card: Option<R>,
        ordinal: u32,
    },
    /// A permanent was tapped to pay the cost of an ability of `source`.
    TappedForAbility { permanent: Option<R>, source: R },
    /// A player's turn ended: one fact a player, the latest.
    TurnEnded { player: PlayerId },
    /// One public act of a player this turn. It names no object.
    Tallied {
        player: PlayerId,
        tally: PlayerTally,
        amount: GameInt,
    },
    /// One move of an object this turn, with its public characteristics. The
    /// reference identifies the object for "another".
    Moved {
        object: Option<R>,
        change: Arc<HistoryMove>,
    },
    /// One object acted on another (rules 509.1, 702.122b, 702.171c and
    /// 120.3), one fact however often with the same characteristics. Each
    /// face keeps what the object was at that moment (rule 608.2i).
    Paired {
        act: PairAct,
        actor: R,
        object: R,
        actor_face: Arc<HistoryMove>,
        object_face: Arc<HistoryMove>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryRecipient<R = ObjectReference> {
    Player(PlayerId),
    Object(R),
}

impl<R, T, F> HistoryFact<R, T, F> {
    /// This fact with its references, turn and flow mapped exactly.
    ///
    /// # Errors
    /// The first mapping that fails.
    pub fn try_map<R2, T2, F2, E>(
        &self,
        mut reference: impl FnMut(&R) -> Result<R2, E>,
        turn: impl FnOnce(&T) -> Result<T2, E>,
        flow: impl FnOnce(&F) -> Result<F2, E>,
    ) -> Result<HistoryFact<R2, T2, F2>, E> {
        let mut recipient = |value: &HistoryRecipient<R>| -> Result<HistoryRecipient<R2>, E> {
            Ok(match value {
                HistoryRecipient::Player(player) => HistoryRecipient::Player(*player),
                HistoryRecipient::Object(object) => HistoryRecipient::Object(reference(object)?),
            })
        };
        let kind = match &self.kind {
            HistoryFactKind::FriendlyTargeted { object } => HistoryFactKind::FriendlyTargeted {
                object: reference(object)?,
            },
            HistoryFactKind::Happened { object, happening } => HistoryFactKind::Happened {
                object: reference(object)?,
                happening: *happening,
            },
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => HistoryFactKind::PermanentAcquired {
                permanent: reference(permanent)?,
                controller: *controller,
            },
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient: damaged,
                amount,
            } => HistoryFactKind::Damage {
                recipient: recipient(damaged)?,
                source: source.as_ref().map(&mut reference).transpose()?,
                source_types: *source_types,
                recipient_types: *recipient_types,
                amount: *amount,
            },
            HistoryFactKind::DamagedThisGame {
                source,
                recipient: damaged,
            } => HistoryFactKind::DamagedThisGame {
                recipient: recipient(damaged)?,
                source: reference(source)?,
            },
            HistoryFactKind::Died { creature, arrivals } => HistoryFactKind::Died {
                creature: reference(creature)?,
                arrivals: arrivals
                    .iter()
                    .map(&mut reference)
                    .collect::<Result<_, _>>()?,
            },
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => HistoryFactKind::Drew {
                player: *player,
                card: card.as_ref().map(&mut reference).transpose()?,
                ordinal: *ordinal,
            },
            HistoryFactKind::TappedForAbility { permanent, source } => {
                HistoryFactKind::TappedForAbility {
                    source: reference(source)?,
                    permanent: permanent.as_ref().map(&mut reference).transpose()?,
                }
            }
            HistoryFactKind::LifeGained { player, amount } => HistoryFactKind::LifeGained {
                player: *player,
                amount: *amount,
            },
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => HistoryFactKind::Tallied {
                player: *player,
                tally: *tally,
                amount: *amount,
            },
            HistoryFactKind::PermanentLeft { controller } => HistoryFactKind::PermanentLeft {
                controller: *controller,
            },
            HistoryFactKind::NonlandPermanentEntered { controller } => {
                HistoryFactKind::NonlandPermanentEntered {
                    controller: *controller,
                }
            }
            HistoryFactKind::Discarded { player, card } => HistoryFactKind::Discarded {
                player: *player,
                card: reference(card)?,
            },
            HistoryFactKind::NonlandPermanentLeft => HistoryFactKind::NonlandPermanentLeft,
            HistoryFactKind::SpellWarped => HistoryFactKind::SpellWarped,
            HistoryFactKind::TurnEnded { player } => HistoryFactKind::TurnEnded { player: *player },
            HistoryFactKind::Moved { object, change } => HistoryFactKind::Moved {
                object: object.as_ref().map(&mut reference).transpose()?,
                change: change.clone(),
            },
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => HistoryFactKind::Paired {
                act: *act,
                actor: reference(actor)?,
                object: reference(object)?,
                actor_face: actor_face.clone(),
                object_face: object_face.clone(),
            },
        };
        Ok(HistoryFact {
            flow: flow(&self.flow)?,
            turn: turn(&self.turn)?,
            span: self.span,
            kind,
        })
    }

    /// This fact as a viewer knows it, its references, turn and flow mapped:
    /// a reference `reference` cannot map is forgotten where the fact can do
    /// without it, and the fact is unknown where it cannot.
    pub fn map_known<R2, T2, F2>(
        &self,
        mut reference: impl FnMut(&R) -> Option<R2>,
        turn: impl FnOnce(&T) -> Option<T2>,
        flow: impl FnOnce(&F) -> Option<F2>,
    ) -> Option<HistoryFact<R2, T2, F2>> {
        let mut recipient = |value: &HistoryRecipient<R>| -> Option<HistoryRecipient<R2>> {
            Some(match value {
                HistoryRecipient::Player(player) => HistoryRecipient::Player(*player),
                HistoryRecipient::Object(object) => HistoryRecipient::Object(reference(object)?),
            })
        };
        let kind = match &self.kind {
            HistoryFactKind::FriendlyTargeted { object } => HistoryFactKind::FriendlyTargeted {
                object: reference(object)?,
            },
            HistoryFactKind::Happened { object, happening } => HistoryFactKind::Happened {
                object: reference(object)?,
                happening: *happening,
            },
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => HistoryFactKind::PermanentAcquired {
                permanent: reference(permanent)?,
                controller: *controller,
            },
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient: damaged,
                amount,
            } => HistoryFactKind::Damage {
                recipient: recipient(damaged)?,
                source: source.as_ref().and_then(&mut reference),
                source_types: *source_types,
                recipient_types: *recipient_types,
                amount: *amount,
            },
            HistoryFactKind::DamagedThisGame {
                source,
                recipient: damaged,
            } => HistoryFactKind::DamagedThisGame {
                recipient: recipient(damaged)?,
                source: reference(source)?,
            },
            HistoryFactKind::Died { creature, arrivals } => HistoryFactKind::Died {
                creature: reference(creature)?,
                arrivals: arrivals.iter().filter_map(&mut reference).collect(),
            },
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => HistoryFactKind::Drew {
                player: *player,
                card: card.as_ref().and_then(&mut reference),
                ordinal: *ordinal,
            },
            HistoryFactKind::TappedForAbility { permanent, source } => {
                HistoryFactKind::TappedForAbility {
                    source: reference(source)?,
                    permanent: permanent.as_ref().and_then(&mut reference),
                }
            }
            HistoryFactKind::LifeGained { player, amount } => HistoryFactKind::LifeGained {
                player: *player,
                amount: *amount,
            },
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => HistoryFactKind::Tallied {
                player: *player,
                tally: *tally,
                amount: *amount,
            },
            HistoryFactKind::PermanentLeft { controller } => HistoryFactKind::PermanentLeft {
                controller: *controller,
            },
            HistoryFactKind::NonlandPermanentEntered { controller } => {
                HistoryFactKind::NonlandPermanentEntered {
                    controller: *controller,
                }
            }
            HistoryFactKind::Discarded { player, card } => HistoryFactKind::Discarded {
                player: *player,
                card: reference(card)?,
            },
            HistoryFactKind::NonlandPermanentLeft => HistoryFactKind::NonlandPermanentLeft,
            HistoryFactKind::SpellWarped => HistoryFactKind::SpellWarped,
            HistoryFactKind::TurnEnded { player } => HistoryFactKind::TurnEnded { player: *player },
            HistoryFactKind::Moved { object, change } => HistoryFactKind::Moved {
                object: object.as_ref().and_then(&mut reference),
                change: change.clone(),
            },
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => HistoryFactKind::Paired {
                act: *act,
                actor: reference(actor)?,
                object: reference(object)?,
                actor_face: actor_face.clone(),
                object_face: object_face.clone(),
            },
        };
        Some(HistoryFact {
            flow: flow(&self.flow)?,
            turn: turn(&self.turn)?,
            span: self.span,
            kind,
        })
    }
}

impl<R: Eq, T: Eq, F: Eq> HistoryFact<R, T, F> {
    /// Whether the history keeps this fact once and `kept` is that fact.
    #[inline]
    pub(in crate::state) fn can_repeat(&self) -> bool {
        self.span == HistorySpan::Game
            || matches!(
                self.kind,
                HistoryFactKind::PermanentAcquired { .. }
                    | HistoryFactKind::Paired { .. }
                    | HistoryFactKind::Happened {
                        happening: Happening::TurnedFaceUp | Happening::NoncombatDamaged,
                        ..
                    }
            )
    }

    #[inline]
    pub(in crate::state) fn repeats(&self, kept: &Self) -> bool {
        self.can_repeat()
            && kept.span == self.span
            && kept.flow == self.flow
            && (self.span == HistorySpan::Game || kept.turn == self.turn)
            && kept.kind == self.kind
    }
}

impl<R> HistoryFactKind<R> {
    /// Validate retained names even if the cast object is no longer bound.
    #[must_use]
    pub fn valid_cast_names(&self, catalog: &vizier_content_magic::DefinitionCatalog) -> bool {
        match self {
            Self::Moved { change, .. } => change.valid_cast_names(catalog),
            Self::Paired {
                actor_face,
                object_face,
                ..
            } => actor_face.valid_pair_face() && object_face.valid_pair_face(),
            Self::FriendlyTargeted { .. }
            | Self::Happened { .. }
            | Self::PermanentAcquired { .. }
            | Self::Discarded { .. }
            | Self::NonlandPermanentLeft
            | Self::SpellWarped
            | Self::Damage { .. }
            | Self::DamagedThisGame { .. }
            | Self::Died { .. }
            | Self::PermanentLeft { .. }
            | Self::LifeGained { .. }
            | Self::NonlandPermanentEntered { .. }
            | Self::Drew { .. }
            | Self::TappedForAbility { .. }
            | Self::TurnEnded { .. }
            | Self::Tallied { .. } => true,
        }
    }

    /// A retained permanent and the turn event that requires its record.
    #[must_use]
    pub fn permanent_event(&self) -> Option<(&R, Happening)> {
        match self {
            Self::Happened { object, happening } => match happening {
                Happening::TurnedFaceUp | Happening::NoncombatDamaged => Some((object, *happening)),
                Happening::Targeted
                | Happening::Tapped
                | Happening::Milled
                | Happening::RetainedDraw
                | Happening::Discarded
                | Happening::CountersPut(_)
                | Happening::AttackedPlayer(_)
                | Happening::CountersPutBy { .. }
                | Happening::ExcessDamaged(_)
                | Happening::TargetedBy(_) => None,
            },
            Self::FriendlyTargeted { .. }
            | Self::PermanentAcquired { .. }
            | Self::Discarded { .. }
            | Self::NonlandPermanentLeft
            | Self::SpellWarped
            | Self::Damage { .. }
            | Self::DamagedThisGame { .. }
            | Self::Died { .. }
            | Self::PermanentLeft { .. }
            | Self::LifeGained { .. }
            | Self::NonlandPermanentEntered { .. }
            | Self::Drew { .. }
            | Self::TappedForAbility { .. }
            | Self::TurnEnded { .. }
            | Self::Tallied { .. }
            | Self::Moved { .. }
            | Self::Paired { .. } => None,
        }
    }

    /// The amount, if this is the tally `tally` of `player`.
    pub fn tally_amount(&self, player: PlayerId, tally: PlayerTally) -> Option<GameInt> {
        if let Self::Tallied {
            player: kept,
            tally: recorded,
            amount,
        } = self
            && *kept == player
            && *recorded == tally
        {
            Some(*amount)
        } else {
            None
        }
    }
}

impl<R: Clone + Eq, T: Clone + Eq, F: Clone + Eq> RulesHistory<R, T, F> {
    /// This history with `fact` recorded: a fact of the game is kept once,
    /// and a player's turn ending or total of the game replaces the one
    /// before.
    pub fn record(&mut self, fact: HistoryFact<R, T, F>) {
        if let HistoryFactKind::TurnEnded { player } = fact.kind {
            self.facts.retain(|kept| {
                kept.flow != fact.flow
                    || !matches!(kept.kind, HistoryFactKind::TurnEnded { player: ended } if ended == player)
            });
        } else if let HistoryFactKind::Tallied { player, tally, .. } = fact.kind
            && tally.is_game_total()
        {
            // The newest total replaces the one before it.
            self.facts.retain(|kept| {
                kept.flow != fact.flow || kept.kind.tally_amount(player, tally).is_none()
            });
        } else if let HistoryFactKind::Happened {
            object,
            happening: Happening::ExcessDamaged(amount),
        } = &fact.kind
        {
            // The new sum replaces the fact of the object.
            let earlier = |kept: &HistoryFact<R, T, F>| match &kept.kind {
                HistoryFactKind::Happened {
                    object: kept_object,
                    happening: Happening::ExcessDamaged(kept_amount),
                } if kept.flow == fact.flow && kept_object == object => Some(*kept_amount),
                HistoryFactKind::FriendlyTargeted { .. }
                | HistoryFactKind::Happened { .. }
                | HistoryFactKind::PermanentAcquired { .. }
                | HistoryFactKind::Discarded { .. }
                | HistoryFactKind::NonlandPermanentLeft
                | HistoryFactKind::SpellWarped
                | HistoryFactKind::Damage { .. }
                | HistoryFactKind::DamagedThisGame { .. }
                | HistoryFactKind::Died { .. }
                | HistoryFactKind::PermanentLeft { .. }
                | HistoryFactKind::LifeGained { .. }
                | HistoryFactKind::NonlandPermanentEntered { .. }
                | HistoryFactKind::Drew { .. }
                | HistoryFactKind::TappedForAbility { .. }
                | HistoryFactKind::TurnEnded { .. }
                | HistoryFactKind::Tallied { .. }
                | HistoryFactKind::Moved { .. }
                | HistoryFactKind::Paired { .. } => None,
            };
            let sum = self
                .facts
                .iter()
                .find_map(earlier)
                .map_or(*amount, |kept| kept.saturating_add(*amount))
                .min(EXCESS_DAMAGE_LIMIT);
            let mut summed = fact.clone();
            if let HistoryFactKind::Happened { happening, .. } = &mut summed.kind {
                *happening = Happening::ExcessDamaged(sum);
            }
            self.facts.retain(|kept| earlier(kept).is_none());
            self.facts.push(summed);
            return;
        } else if self.facts.iter().any(|kept| fact.repeats(kept)) {
            return;
        }
        self.facts.push(fact);
    }

    /// This history with `old` gone: a reference the rules
    /// read through a snapshot becomes the snapshot, any other is forgotten,
    /// and a fact left naming nothing it is about is dropped.
    pub fn follow_departure(&mut self, old: &R, snapshot: &R) {
        let recipient_names_old = |recipient: &HistoryRecipient<R>| matches!(recipient, HistoryRecipient::Object(object) if object == old);
        let names_old = |fact: &HistoryFact<R, T, F>| match &fact.kind {
            HistoryFactKind::Damage {
                source, recipient, ..
            } => source.as_ref() == Some(old) || recipient_names_old(recipient),
            HistoryFactKind::DamagedThisGame { source, recipient } => {
                source == old || recipient_names_old(recipient)
            }
            HistoryFactKind::FriendlyTargeted { object }
            | HistoryFactKind::Happened { object, .. } => object == old,
            HistoryFactKind::PermanentAcquired { permanent, .. } => permanent == old,
            HistoryFactKind::Died { creature, arrivals } => {
                creature == old || arrivals.contains(old)
            }
            HistoryFactKind::Drew { card, .. } => card.as_ref() == Some(old),
            HistoryFactKind::TappedForAbility { permanent, source } => {
                permanent.as_ref() == Some(old) || source == old
            }
            HistoryFactKind::Discarded { card, .. } => card == old,
            HistoryFactKind::Moved { object, .. } => object.as_ref() == Some(old),
            HistoryFactKind::Paired { actor, object, .. } => actor == old || object == old,
            HistoryFactKind::PermanentLeft { .. }
            | HistoryFactKind::NonlandPermanentLeft
            | HistoryFactKind::SpellWarped
            | HistoryFactKind::LifeGained { .. }
            | HistoryFactKind::Tallied { .. }
            | HistoryFactKind::NonlandPermanentEntered { .. }
            | HistoryFactKind::TurnEnded { .. } => false,
        };
        if !self.facts.iter().any(names_old) {
            return;
        }
        let follow = |reference: &mut R| {
            if reference == old {
                *reference = snapshot.clone();
            }
        };
        let forget = |reference: &mut Option<R>| {
            if reference.as_ref() == Some(old) {
                *reference = None;
            }
        };
        self.facts.retain_mut(|fact| {
            match &mut fact.kind {
                HistoryFactKind::Damage {
                    source, recipient, ..
                } => {
                    if let Some(source) = source {
                        follow(source);
                    }
                    if let HistoryRecipient::Object(object) = recipient {
                        follow(object);
                    }
                }
                HistoryFactKind::DamagedThisGame { source, recipient } => {
                    if recipient_names_old(recipient) {
                        return false;
                    }
                    // An ability already on the stack can still ask what
                    // this exact source incarnation damaged before it left.
                    follow(source);
                }
                HistoryFactKind::Happened { object, happening } if happening.outlives_object() => {
                    follow(object);
                }
                HistoryFactKind::FriendlyTargeted { object }
                | HistoryFactKind::Happened { object, .. } => {
                    if object == old {
                        return false;
                    }
                }
                HistoryFactKind::PermanentAcquired { permanent, .. } => follow(permanent),
                HistoryFactKind::Died { creature, arrivals } => {
                    follow(creature);
                    arrivals.retain(|arrival| arrival != old);
                }
                HistoryFactKind::Drew { card, .. } => forget(card),
                HistoryFactKind::TappedForAbility { permanent, source } => {
                    forget(permanent);
                    follow(source);
                }
                HistoryFactKind::Discarded { card, .. } => {
                    if card == old {
                        return false;
                    }
                }
                HistoryFactKind::Paired { actor, object, .. } => {
                    follow(actor);
                    follow(object);
                }
                // "Another" still names an object that has moved on.
                HistoryFactKind::Moved { object, .. } => {
                    if let Some(object) = object {
                        follow(object);
                    }
                }
                HistoryFactKind::PermanentLeft { .. }
                | HistoryFactKind::NonlandPermanentLeft
                | HistoryFactKind::SpellWarped
                | HistoryFactKind::LifeGained { .. }
                | HistoryFactKind::Tallied { .. }
                | HistoryFactKind::NonlandPermanentEntered { .. }
                | HistoryFactKind::TurnEnded { .. } => {}
            }
            true
        });
    }

    /// The players, other than the one whose turn `ending` was, whom combat
    /// damage reached in that turn or in an earlier one after their last turn.
    pub(super) fn damaged_since_their_turn(
        &self,
        flow: &F,
        ending: &T,
        active: PlayerId,
    ) -> std::collections::BTreeSet<PlayerId> {
        self.facts
            .iter()
            .filter(|fact| &fact.flow == flow && &fact.turn == ending)
            .filter_map(|fact| {
                if let HistoryFactKind::Tallied { player, tally, .. } = &fact.kind
                    && *player != active
                    && matches!(
                        tally,
                        PlayerTally::CombatDamaged | PlayerTally::CombatDamagedSinceTheirTurn
                    )
                {
                    Some(*player)
                } else {
                    None
                }
            })
            .collect()
    }

    /// The players that `active` declared an attack on in the turn that
    /// ends, one bit for each, and whether an earlier turn of that player
    /// left such a record. Only a release that reads it records the attacks.
    pub(super) fn attacked_in_turn(&self, flow: &F, ending: &T, active: PlayerId) -> (i64, bool) {
        let mut attacked = 0;
        let mut earlier = false;
        for fact in self.facts.iter().filter(|fact| &fact.flow == flow) {
            let HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } = &fact.kind
            else {
                continue;
            };
            if *player != active {
                continue;
            }
            if *tally == PlayerTally::AttackedInLastTurn {
                earlier = true;
            } else if *tally == PlayerTally::AttackedPlayer && &fact.turn == ending {
                attacked |= super::player_bit(amount.get());
            }
        }
        (attacked, earlier)
    }

    /// Forget the attacks of the last turn of `player`.
    pub(super) fn forget_attacks(&mut self, flow: &F, player: PlayerId) {
        self.facts.retain(|fact| {
            &fact.flow != flow
                || fact
                    .kind
                    .tally_amount(player, PlayerTally::AttackedInLastTurn)
                    .is_none()
        });
    }

    /// This history as `turn` begins in `flow`: the facts of earlier turns
    /// that last a turn are gone.
    #[must_use]
    pub fn at_turn(&self, flow: &F, turn: &T) -> Self {
        let mut kept = self.facts.clone();
        kept.retain(|fact| {
            fact.span == HistorySpan::Game || &fact.flow != flow || &fact.turn == turn
        });
        Self { facts: kept }
    }
}

impl RulesHistory {
    pub(super) fn follow_transition(&mut self, transition: &ZoneTransition) {
        self.follow_departure(
            &ObjectReference::Live(transition.old_object),
            &ObjectReference::LastKnown(transition.last_known.id),
        );
    }
}

#[cfg(test)]
mod retained_draw_tests {
    use super::*;

    #[test]
    fn a_draw_receipt_does_not_follow_a_card_out_of_hand() {
        assert_eq!(Happening::RetainedDraw.code(), 11);
        assert_eq!(Happening::from_code(11), Some(Happening::RetainedDraw));
        assert_eq!(Happening::from_code(15), None);
        let mut history = RulesHistory::<u32, u32, u32>::default();
        let player = PlayerId(1);
        for kind in [
            HistoryFactKind::Drew {
                player,
                card: Some(2),
                ordinal: 1,
            },
            HistoryFactKind::Happened {
                object: 2,
                happening: Happening::RetainedDraw,
            },
        ] {
            history.record(HistoryFact {
                flow: 1,
                turn: 1,
                span: HistorySpan::Turn,
                kind,
            });
        }
        history.follow_departure(&2, &3);
        assert_eq!(history.facts.len(), 1);
        assert!(matches!(
            history.facts[0].kind,
            HistoryFactKind::Drew {
                card: None,
                ordinal: 1,
                ..
            }
        ));
    }
}

#[cfg(test)]
mod face_up_tests {
    use super::*;
    use crate::state::{HistoryObservation, HistoryObservationKind};

    #[test]
    fn turned_face_up_follows_only_the_old_incarnation_for_one_turn() {
        assert_eq!(Happening::TurnedFaceUp.code(), 13);
        assert_eq!(Happening::from_code(13), Some(Happening::TurnedFaceUp));
        assert_eq!(Happening::from_code(15), None);
        let mut history = RulesHistory::<u32, u32, u32>::default();
        let changed = HistoryObservation {
            flow: 7,
            turn: 1,
            kind: HistoryObservationKind::Happened {
                object: 11,
                happening: Happening::TurnedFaceUp,
            },
        };
        history.observe(&changed).unwrap();
        assert_eq!(
            history.plan_append(std::slice::from_ref(&changed)).unwrap(),
            Some(vec![])
        );
        history.observe(&changed).unwrap();
        assert_eq!(history.facts.len(), 1);
        history.follow_departure(&11, &12);
        assert_eq!(
            history.facts[0].kind.permanent_event(),
            Some((&12, Happening::TurnedFaceUp))
        );
        history
            .observe(&HistoryObservation {
                flow: 7,
                turn: 2,
                kind: HistoryObservationKind::TurnBegan {
                    ending: 1,
                    player: PlayerId(1),
                },
            })
            .unwrap();
        assert!(
            history
                .facts
                .iter()
                .all(|fact| fact.kind.permanent_event().is_none())
        );
    }
}

#[cfg(test)]
mod noncombat_damage_tests {
    use super::{Happening, HistoryFactKind, RulesHistory};
    use crate::state::{HistoryObservation, HistoryObservationKind};

    #[test]
    fn noncombat_damage_follows_a_snapshot_but_never_its_successor() {
        let mark = Happening::NoncombatDamaged;
        assert_eq!(mark.code(), 14);
        assert_eq!(Happening::from_code(14), Some(mark));
        assert_eq!(Happening::from_code(15), None);
        let observed = HistoryObservation {
            flow: 1,
            turn: 8,
            kind: HistoryObservationKind::Happened {
                object: 5,
                happening: mark,
            },
        };
        let mut history = RulesHistory::<u32, u32, u32>::default();
        let batch = [observed.clone(), observed];
        let appended = history.plan_append(&batch).unwrap().unwrap();
        assert_eq!(appended.len(), 1);
        assert!(history.observe_batch_in_place(&batch).unwrap());
        assert!(history.facts.iter().eq(&appended));
        assert!(history.plan_append(&batch).unwrap().unwrap().is_empty());
        history.follow_departure(&5, &17);
        assert_eq!(history.facts[0].kind.permanent_event(), Some((&17, mark)));
        assert_eq!(
            history.facts[0].kind,
            HistoryFactKind::Happened {
                object: 17,
                happening: mark
            }
        );
        assert_eq!(history.at_turn(&2, &9), history);
        assert!(history.at_turn(&1, &9).facts.is_empty());
    }
}
