//! A watch on damage as it is dealt (CR 120, 603.2c). The trigger's object
//! filter tests the source of the damage, and an observation condition tests
//! a damaged permanent.

/// How one damage event divides into observations (CR 603.2c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageWatchGrouping {
    /// One for each matching source and each matching recipient it damaged.
    EachPair,
    /// One for each matching source, however many matching recipients it
    /// damaged.
    EachSource,
    /// One for each matching recipient, however many matching sources damaged
    /// it.
    EachRecipient,
    /// One for the whole event.
    Batch,
    /// One for the whole event, whose amount is the number of players that it
    /// damaged ("for each opponent dealt damage").
    BatchPlayers,
}

/// The players whose damage an observer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamagedPlayers {
    /// Damage to a player is not part of the watched event.
    Excluded,
    Any,
    /// Opponents of the observing ability's controller.
    Opponents,
    /// The observing ability's controller.
    Controller,
    /// The player that the source is attached to.
    Attached,
    /// Every player other than the observing ability's controller.
    Others,
    /// The owner of the source of the damage.
    SourceOwner,
    /// A player who controls more lands than the observing ability's
    /// controller.
    MoreLands,
}

/// Which damage is watched: combat or noncombat damage (CR 120.2), or the
/// excess of damage over lethal damage (CR 120.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKindFilter {
    Any,
    Combat,
    Noncombat,
    /// The excess damage dealt to each damaged permanent.
    Excess,
    /// The excess damage of noncombat damage only.
    ExcessNoncombat,
}

/// The kind of object that the watched source is (CR 109.1, 609.7a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageDealer {
    /// Any source of damage.
    Object,
    Permanent,
    /// A spell, also after it left the stack (CR 608.2h).
    Spell,
    /// The permanent that the observing source is attached to.
    AttachedHost,
}

/// The part that the object a created watcher records takes in the damage
/// (CR 603.7c). A printed watch records none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageRecorded {
    Nothing,
    /// The recorded object dealt the damage.
    Dealer,
    /// The recorded permanent was dealt the damage.
    Recipient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageWatch {
    pub grouping: DamageWatchGrouping,
    pub players: DamagedPlayers,
    /// Damage to a permanent is part of the watched event.
    pub permanents: bool,
    pub kind: DamageKindFilter,
    pub dealer: DamageDealer,
    pub recorded: DamageRecorded,
}

const GROUPINGS: [DamageWatchGrouping; 4] = [
    DamageWatchGrouping::EachPair,
    DamageWatchGrouping::EachSource,
    DamageWatchGrouping::EachRecipient,
    DamageWatchGrouping::Batch,
];
/// The first four take the two bits of the first payload layout; a later
/// relation sets the bit of weight `PLAYERS_HIGH` as well.
const PLAYERS: [DamagedPlayers; 8] = [
    DamagedPlayers::Excluded,
    DamagedPlayers::Any,
    DamagedPlayers::Opponents,
    DamagedPlayers::Controller,
    DamagedPlayers::Attached,
    DamagedPlayers::Others,
    DamagedPlayers::SourceOwner,
    DamagedPlayers::MoreLands,
];
const PLAYERS_HIGH: usize = 2048;
/// Set beside the grouping bits of `Batch` for `BatchPlayers`.
const COUNTS_PLAYERS: usize = 8192;
/// The first four take the two bits of the first payload layout; a later kind
/// sets the bit of weight `KINDS_HIGH` as well.
const KINDS: [DamageKindFilter; 5] = [
    DamageKindFilter::Any,
    DamageKindFilter::Combat,
    DamageKindFilter::Noncombat,
    DamageKindFilter::Excess,
    DamageKindFilter::ExcessNoncombat,
];
const KINDS_HIGH: usize = 4096;
const DEALERS: [DamageDealer; 4] = [
    DamageDealer::Object,
    DamageDealer::Permanent,
    DamageDealer::Spell,
    DamageDealer::AttachedHost,
];
const RECORDED: [DamageRecorded; 3] = [
    DamageRecorded::Nothing,
    DamageRecorded::Dealer,
    DamageRecorded::Recipient,
];

impl DamageWatch {
    /// The catalog subject tag of a watch that `code` describes.
    pub const CODED_TAG: u8 = 41;

    /// The catalog subject tags 36 to 39 name combat damage that a permanent
    /// deals to players.
    #[must_use]
    pub const fn fixed_tag(self) -> Option<u8> {
        if self.permanents
            || !matches!(self.kind, DamageKindFilter::Combat)
            || !matches!(self.dealer, DamageDealer::Permanent)
            || !matches!(self.recorded, DamageRecorded::Nothing)
        {
            return None;
        }
        match (self.grouping, self.players) {
            (DamageWatchGrouping::EachPair, DamagedPlayers::Any) => Some(36),
            (DamageWatchGrouping::EachPair, DamagedPlayers::Opponents) => Some(37),
            (DamageWatchGrouping::EachRecipient, DamagedPlayers::Any) => Some(38),
            (DamageWatchGrouping::EachRecipient, DamagedPlayers::Opponents) => Some(39),
            (
                DamageWatchGrouping::EachPair | DamageWatchGrouping::EachRecipient,
                DamagedPlayers::Excluded
                | DamagedPlayers::Controller
                | DamagedPlayers::Attached
                | DamagedPlayers::Others
                | DamagedPlayers::SourceOwner
                | DamagedPlayers::MoreLands,
            )
            | (
                DamageWatchGrouping::EachSource
                | DamageWatchGrouping::Batch
                | DamageWatchGrouping::BatchPlayers,
                _,
            ) => None,
        }
    }

    #[must_use]
    pub const fn from_fixed_tag(tag: u8) -> Option<Self> {
        let (grouping, players) = match tag {
            36 => (DamageWatchGrouping::EachPair, DamagedPlayers::Any),
            37 => (DamageWatchGrouping::EachPair, DamagedPlayers::Opponents),
            38 => (DamageWatchGrouping::EachRecipient, DamagedPlayers::Any),
            39 => (
                DamageWatchGrouping::EachRecipient,
                DamagedPlayers::Opponents,
            ),
            _ => return None,
        };
        Some(Self {
            grouping,
            players,
            permanents: false,
            kind: DamageKindFilter::Combat,
            dealer: DamageDealer::Permanent,
            recorded: DamageRecorded::Nothing,
        })
    }

    /// Stable payload of `CODED_TAG`.
    #[must_use]
    pub fn code(self) -> u16 {
        let (grouping, counts) = if self.grouping == DamageWatchGrouping::BatchPlayers {
            (DamageWatchGrouping::Batch, COUNTS_PLAYERS)
        } else {
            (self.grouping, 0)
        };
        let grouping = GROUPINGS.iter().position(|value| *value == grouping);
        let players = PLAYERS.iter().position(|value| *value == self.players);
        let kind = KINDS.iter().position(|value| *value == self.kind);
        let dealer = DEALERS.iter().position(|value| *value == self.dealer);
        let recorded = RECORDED.iter().position(|value| *value == self.recorded);
        let index = grouping.unwrap_or(0)
            + 4 * (players.unwrap_or(0) % 4)
            + PLAYERS_HIGH * (players.unwrap_or(0) / 4)
            + 16 * usize::from(self.permanents)
            + 32 * (kind.unwrap_or(0) % 4)
            + KINDS_HIGH * (kind.unwrap_or(0) / 4)
            + 128 * dealer.unwrap_or(0)
            + 512 * recorded.unwrap_or(0)
            + counts;
        u16::try_from(index).unwrap_or(u16::MAX)
    }

    /// Decode a payload. A watch has one encoding, and it has a recipient.
    #[must_use]
    pub fn from_code(code: u16) -> Option<Self> {
        let counts = usize::from(code) / COUNTS_PLAYERS;
        let index = usize::from(code) % COUNTS_PLAYERS;
        if counts > 1 || index >= 2 * KINDS_HIGH {
            return None;
        }
        let grouping = match (counts, GROUPINGS[index % 4]) {
            (0, grouping) => grouping,
            (_, DamageWatchGrouping::Batch) => DamageWatchGrouping::BatchPlayers,
            (
                _,
                DamageWatchGrouping::EachPair
                | DamageWatchGrouping::EachSource
                | DamageWatchGrouping::EachRecipient
                | DamageWatchGrouping::BatchPlayers,
            ) => return None,
        };
        let watch = Self {
            grouping,
            players: *PLAYERS.get((index / 4) % 4 + 4 * ((index / PLAYERS_HIGH) % 2))?,
            permanents: (index / 16) % 2 == 1,
            kind: *KINDS.get((index / 32) % 4 + 4 * (index / KINDS_HIGH))?,
            dealer: DEALERS[(index / 128) % 4],
            recorded: *RECORDED.get((index % PLAYERS_HIGH) / 512)?,
        };
        (watch.has_recipient()
            && watch.excess_is_named()
            && watch.counts_named_players()
            && watch.fixed_tag().is_none())
        .then_some(watch)
    }

    /// Whether the watch counts excess damage.
    #[must_use]
    pub const fn watches_excess(self) -> bool {
        match self.kind {
            DamageKindFilter::Excess | DamageKindFilter::ExcessNoncombat => true,
            DamageKindFilter::Any | DamageKindFilter::Combat | DamageKindFilter::Noncombat => false,
        }
    }

    /// Excess damage belongs to one damaged permanent, whatever dealt the
    /// damage (CR 120.10). A watch of it observes permanents only, from any
    /// source.
    #[must_use]
    pub const fn excess_is_named(self) -> bool {
        !self.watches_excess()
            || self.permanents
                && matches!(self.players, DamagedPlayers::Excluded)
                && matches!(self.dealer, DamageDealer::Object)
                && matches!(
                    self.grouping,
                    DamageWatchGrouping::EachRecipient | DamageWatchGrouping::Batch
                )
    }

    /// A count of damaged players watches damage to players only.
    #[must_use]
    pub fn counts_named_players(self) -> bool {
        self.grouping != DamageWatchGrouping::BatchPlayers
            || !self.permanents && self.players != DamagedPlayers::Excluded
    }

    #[must_use]
    pub fn has_recipient(self) -> bool {
        self.permanents || self.players != DamagedPlayers::Excluded
    }

    /// A source-grouped observation can ask whether any one recipient
    /// was dealt a particular amount by this source (CR 120.4, 603.2c).
    #[must_use]
    pub fn tests_each_recipient(self) -> bool {
        self.grouping == DamageWatchGrouping::EachSource
            && self.permanents
            && self.players == DamagedPlayers::Any
            && self.recorded == DamageRecorded::Nothing
            && !self.watches_excess()
    }

    /// Only a pair of one source and one permanent has both operands.
    #[must_use]
    pub fn tests_recipient_toughness(self) -> bool {
        self.grouping == DamageWatchGrouping::EachPair
            && self.stores_damaged()
            && self.recorded == DamageRecorded::Nothing
            && !self.watches_excess()
    }

    /// Whether each observation has one source of damage (rule 603.2c).
    #[must_use]
    pub const fn stores_dealer(self) -> bool {
        matches!(
            self.grouping,
            DamageWatchGrouping::EachPair | DamageWatchGrouping::EachSource
        )
    }

    /// Whether each observation has one damaged permanent.
    #[must_use]
    pub const fn stores_damaged(self) -> bool {
        self.permanents
            && matches!(self.players, DamagedPlayers::Excluded)
            && matches!(
                self.grouping,
                DamageWatchGrouping::EachPair | DamageWatchGrouping::EachRecipient
            )
    }

    /// Damage to the ability's controller can name only the player who
    /// controls the source as "that player" (rule 109.5). One observation has
    /// one such player when it keeps one source, or when it is combat damage,
    /// which only an attacking player's creatures deal to a player (rule
    /// 510.1b). The observer stores that player for a program that names it.
    #[must_use]
    pub const fn names_dealer_controller(self) -> bool {
        !self.permanents
            && matches!(self.players, DamagedPlayers::Controller)
            && (matches!(
                self.grouping,
                DamageWatchGrouping::EachPair | DamageWatchGrouping::EachSource
            ) || matches!(self.kind, DamageKindFilter::Combat))
    }

    #[must_use]
    pub const fn stores_player(self) -> bool {
        !self.permanents
            && matches!(
                self.grouping,
                DamageWatchGrouping::EachPair | DamageWatchGrouping::EachRecipient
            )
    }
}
