//! Operands of a permission to play cards from a zone (rules 116.2a, 305.1
//! and 601.3). A static permission, a permission that a resolution grants and
//! an offer as something resolves hold the same list of typed terms. A cost
//! that a permission adds is content: the ability that states the permission
//! holds it as its additional costs.

#![forbid(clippy::wildcard_enum_match_arm)]

/// The zone the permission names, relative to the player who has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayZone {
    Graveyard,
    Exile,
    LibraryTop,
    /// A card that a move put into a graveyard, or into exile where a
    /// replacement sent it there instead (rule 701.17c). Only a granted
    /// permission names it.
    GraveyardOrExile,
}

/// Which cards of the zone the permission is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayPermissionCards {
    /// The card that has the ability, which functions in that zone
    /// (rule 113.6).
    OwnCard,
    /// Every card of the zone that satisfies the predicate. The ability
    /// functions on the battlefield.
    ZoneCards,
    /// The card incarnations of a set register that satisfy the predicate,
    /// for a player and a duration that a resolving spell or ability fixes
    /// (rule 611.2c). The operands after the predicate's words are the cards,
    /// the player and the duration. The zone is where the cards are then.
    Granted,
    /// The cards in exile on the record of the permission's source (rule
    /// 607.2a) that satisfy the predicate and the owner test. A face-down
    /// card is named only to a player who may look at it (rule 406.3b).
    ExiledWith(RecordOwner),
    /// The cards in exile that have a counter of one kind and satisfy the
    /// predicate, of the owners that the mark names. The first conjunct of
    /// the predicate is the counter test. The ability functions on the
    /// battlefield.
    Marked(ExileMark),
}

/// Whose cards of the exile record a permission names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordOwner {
    /// Cards of every owner.
    Any,
    /// Cards that the permitted player owns (rule 108.3).
    Permitted,
    /// Cards belonging to players other than the permitted player.
    NotPermitted,
}

/// Whose marked cards a permission names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExileMark {
    /// Cards that the permitted player owns.
    Owned,
    /// Cards that the permitted player does not own.
    NotOwned,
    /// Cards of every owner.
    Any,
}

/// How the permanent of a permitted spell enters (rule 614.1c).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryTerm {
    #[default]
    None,
    /// One finality counter.
    Finality,
    /// One additional +1/+1 counter.
    PlusOne,
    /// Two additional +1/+1 counters.
    TwoPlusOne,
    /// One additional +1/+1 counter, for a creature spell only.
    PlusOneCreature,
    /// It enters tapped (rule 614.1d).
    Tapped,
}

/// Replacement for this spell's move from the stack to a graveyard (614.1a).
/// This changes neither a move to another zone nor a permanent's later move.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellGraveyard {
    #[default]
    Unchanged,
    Exile,
    OwnersLibraryBottom,
    /// A resolving offer from the caster's graveyard. Only its instant and
    /// sorcery spells are exiled if they would go to that graveyard.
    ExileOwnedInstantOrSorcery,
}

/// What a permission changes about a play. Each term is stated at most once.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayTerms {
    /// The spell is cast without paying its mana cost (rule 118.9), which
    /// makes each announced X zero (rule 107.3b).
    pub free: bool,
    /// A permitted spell is cast by paying life equal to its mana value
    /// rather than paying its mana cost (rules 118.9 and 119.4). X is zero.
    pub life: bool,
    pub mana: GrantMana,
    pub graveyard: SpellGraveyard,
    pub entry: EntryTerm,
}

/// How mana can be spent for a permitted spell (rule 609.4b).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrantMana {
    /// Each unit keeps its own color.
    #[default]
    Normal,
    AnyColor,
    AnyType,
    /// Colorless mana can be spent as each color; other mana keeps its own.
    ColorlessAsAnyColor,
}

impl PlayTerms {
    pub const NORMAL: Self = Self {
        free: false,
        life: false,
        mana: GrantMana::Normal,
        graveyard: SpellGraveyard::Unchanged,
        entry: EntryTerm::None,
    };

    /// The number of codes of the terms with a mana price. As many follow for
    /// a price in life.
    const MANA_CODES: u8 = 72;

    // A grant of a free cast from exile with no other terms.
    const FREE_BOTTOM: u8 = 217;
    const FILTERED_EXILE: u8 = 220;

    /// A small code: the mana term, with three more for a free cast, six more
    /// for a spell that is exiled, twelve for each entry term and 72 for a
    /// price in life. Colorless mana as any color has 144 more; no term has
    /// it together with a price in life.
    #[must_use]
    pub const fn code(self) -> u8 {
        if matches!(self.graveyard, SpellGraveyard::ExileOwnedInstantOrSorcery) {
            return if !self.free
                && !self.life
                && matches!(self.mana, GrantMana::Normal)
                && matches!(self.entry, EntryTerm::None)
            {
                Self::FILTERED_EXILE
            } else {
                u8::MAX
            };
        }
        if matches!(self.graveyard, SpellGraveyard::OwnersLibraryBottom) {
            return if self.free
                && !self.life
                && matches!(self.mana, GrantMana::Normal)
                && matches!(self.entry, EntryTerm::None)
            {
                Self::FREE_BOTTOM
            } else {
                u8::MAX
            };
        }
        if matches!(self.mana, GrantMana::ColorlessAsAnyColor) {
            return 2 * Self::MANA_CODES + self.mana_price_code();
        }
        self.mana_price_code() + if self.life { Self::MANA_CODES } else { 0 }
    }

    const fn mana_price_code(self) -> u8 {
        let mana = match self.mana {
            GrantMana::Normal | GrantMana::ColorlessAsAnyColor => 0,
            GrantMana::AnyColor => 1,
            GrantMana::AnyType => 2,
        };
        let entry = match self.entry {
            EntryTerm::None => 0,
            EntryTerm::Finality => 1,
            EntryTerm::PlusOne => 2,
            EntryTerm::TwoPlusOne => 3,
            EntryTerm::PlusOneCreature => 4,
            EntryTerm::Tapped => 5,
        };
        mana + if self.free { 3 } else { 0 }
            + if matches!(self.graveyard, SpellGraveyard::Exile) {
                6
            } else {
                0
            }
            + 12 * entry
    }

    /// Refuses every unknown code.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        if code == Self::FILTERED_EXILE {
            return Some(Self {
                graveyard: SpellGraveyard::ExileOwnedInstantOrSorcery,
                ..Self::NORMAL
            });
        }
        if code == Self::FREE_BOTTOM {
            return Some(Self {
                free: true,
                graveyard: SpellGraveyard::OwnersLibraryBottom,
                ..Self::NORMAL
            });
        }
        if code >= 3 * Self::MANA_CODES {
            return None;
        }
        let colorless = code >= 2 * Self::MANA_CODES;
        let life = !colorless && code >= Self::MANA_CODES;
        let code = code % Self::MANA_CODES;
        if colorless && !code.is_multiple_of(3) {
            return None;
        }
        let mana = match code % 3 {
            0 if colorless => GrantMana::ColorlessAsAnyColor,
            0 => GrantMana::Normal,
            1 => GrantMana::AnyColor,
            _ => GrantMana::AnyType,
        };
        let entry = match code / 12 {
            0 => EntryTerm::None,
            1 => EntryTerm::Finality,
            2 => EntryTerm::PlusOne,
            3 => EntryTerm::TwoPlusOne,
            4 => EntryTerm::PlusOneCreature,
            _ => EntryTerm::Tapped,
        };
        Some(Self {
            free: code % 6 >= 3,
            life,
            mana,
            graveyard: if code % 12 >= 6 {
                SpellGraveyard::Exile
            } else {
                SpellGraveyard::Unchanged
            },
            entry,
        })
    }
}

/// What a grant changes about the cost of a spell that is cast by it (rule
/// 601.2f).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantCostChange {
    /// So much more generic mana.
    Increase(u16),
    /// So much less generic mana.
    Reduce(u16),
    /// The spell has undaunted (rule 702.125).
    Undaunted,
}

/// A cost change of a grant, and whether only an opponent of the player who
/// gave the grant pays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantCost {
    pub change: GrantCostChange,
    pub opponents_only: bool,
}

impl GrantCost {
    /// The value in programs and effects.
    #[must_use]
    pub fn code(self) -> i64 {
        let (kind, amount) = match self.change {
            GrantCostChange::Increase(amount) => (0, amount),
            GrantCostChange::Reduce(amount) => (1, amount),
            GrantCostChange::Undaunted => (2, 0),
        };
        i64::from(amount) * 8 + kind * 2 + i64::from(self.opponents_only)
    }

    /// Refuses every unknown code.
    #[must_use]
    pub fn from_code(code: i64) -> Option<Self> {
        let amount = u16::try_from(code.checked_div_euclid(8)?).ok()?;
        let low = code.rem_euclid(8);
        let change = match low / 2 {
            0 if amount > 0 => GrantCostChange::Increase(amount),
            1 if amount > 0 => GrantCostChange::Reduce(amount),
            2 if amount == 0 => GrantCostChange::Undaunted,
            _ => return None,
        };
        Some(Self {
            change,
            opponents_only: low % 2 == 1,
        })
    }
}

/// Whether the permission is to play lands, to cast spells, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayActions {
    Lands,
    Spells,
    LandsAndSpells,
    /// Spells, each of which may be cast as though it had flash if this
    /// permission casts it (rule 702.8a).
    SpellsAsFlash,
}

/// How often one permission of one object can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayFrequency {
    Unlimited,
    OnceEachTurn,
    /// This many uses among the cards of one grant ("you may play one of
    /// those cards"). A grant alone states it.
    Total(u8),
}

/// The turns during which the permission applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayWindow {
    AnyTurn,
    OwnTurn,
    /// Each player has the permission during their own turn, regardless of
    /// who controls the permanent that grants it.
    EachPlayersTurn,
    /// "During any turn you attacked with three or more creatures": this turn
    /// of the permitted player, once at least this many of their attackers
    /// satisfied the predicate of the grant as they were declared. No
    /// predicate is every attacker. A grant alone states it, as the next two.
    Attacked(u8),
    /// "During any turn you attacked with this creature": this turn of the
    /// permitted player, once the source of the grant attacked.
    AttackedWithSource,
    /// "You may play it if you control a Kavu": while the permitted player
    /// controls a permanent that satisfies the predicate of the grant.
    Controls,
    /// "As long as you've cast another spell this turn": once the permitted
    /// player cast a spell this turn.
    CastSpell,
    /// "During any turn you put a lore counter on this Saga": once the
    /// permitted player put one on the source of the grant this turn, also
    /// where the source has left the battlefield since.
    LoreOnSource,
}

/// The largest count of attackers that a permission window can name.
pub const MAXIMUM_WINDOW_ATTACKERS: u8 = 9;

impl PlayWindow {
    /// Whether the permission asks about the game each time it is used.
    #[must_use]
    pub const fn is_gated(self) -> bool {
        match self {
            Self::AnyTurn | Self::OwnTurn | Self::EachPlayersTurn => false,
            Self::Attacked(_)
            | Self::AttackedWithSource
            | Self::Controls
            | Self::CastSpell
            | Self::LoreOnSource => true,
        }
    }

    /// The operand tag, with the bit of the life payment. Zero is the tag of
    /// a count that no permission names: no decoder takes it.
    const fn tag(self, life: bool) -> u8 {
        let code = match self {
            Self::AnyTurn => 1,
            Self::OwnTurn => 2,
            Self::AttackedWithSource => 5,
            Self::Controls => 7,
            Self::CastSpell => 28,
            Self::LoreOnSource => 48,
            Self::EachPlayersTurn => 50,
            Self::Attacked(count) => {
                if count == 0 || count > MAXIMUM_WINDOW_ATTACKERS {
                    return 0;
                }
                8 + 2 * count
            }
        };
        match self {
            // The first two windows have the tags 1 and 2, and 3 and 4 with
            // the life payment.
            Self::AnyTurn | Self::OwnTurn => code + if life { 2 } else { 0 },
            Self::Attacked(_)
            | Self::EachPlayersTurn
            | Self::AttackedWithSource
            | Self::Controls
            | Self::CastSpell
            | Self::LoreOnSource => code + if life { 1 } else { 0 },
        }
    }

    const fn from_tag(tag: u8) -> Option<(Self, bool)> {
        Some(match tag {
            1 => (Self::AnyTurn, false),
            2 => (Self::OwnTurn, false),
            3 => (Self::AnyTurn, true),
            4 => (Self::OwnTurn, true),
            5 | 6 => (Self::AttackedWithSource, tag == 6),
            7 | 8 => (Self::Controls, tag == 8),
            10..=27 => (Self::Attacked((tag - 8) / 2), tag % 2 == 1),
            28 | 29 => (Self::CastSpell, tag == 29),
            48 | 49 => (Self::LoreOnSource, tag == 49),
            50 => (Self::EachPlayersTurn, false),
            0 | 9 | 30..=47 | 51.. => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayPermission {
    pub zone: PlayZone,
    pub cards: PlayPermissionCards,
    pub actions: PlayActions,
    pub frequency: PlayFrequency,
    pub window: PlayWindow,
    pub terms: PlayTerms,
}

impl PlayPermission {
    /// A library cast filter can consult its permanent's entry choice
    /// (rule 607.2d). Only this atom can read the trailing object parameter.
    #[must_use]
    pub fn binds_creature_choice(self, predicate: &crate::ObjectPredicate, words: usize) -> bool {
        use crate::{EntryValueKind, ObjectPredicate, ValueType};
        if self.zone != PlayZone::LibraryTop
            || self.cards != PlayPermissionCards::ZoneCards
            || self.actions != PlayActions::Spells
        {
            return false;
        }
        let mut reads = false;
        let mut valid = true;
        predicate.visit(&mut |atom| {
            if let Some((index, ValueType::Object)) = atom.input() {
                reads = true;
                valid &= usize::from(index) == words
                    && matches!(
                        atom,
                        ObjectPredicate::ChosenBySource {
                            kind: EntryValueKind::CreatureType,
                            ..
                        }
                    );
            }
        });
        reads && valid
    }

    #[must_use]
    pub const fn lands(self) -> bool {
        match self.actions {
            PlayActions::Lands | PlayActions::LandsAndSpells => true,
            PlayActions::Spells | PlayActions::SpellsAsFlash => false,
        }
    }

    #[must_use]
    pub const fn spells(self) -> bool {
        match self.actions {
            PlayActions::Spells | PlayActions::LandsAndSpells | PlayActions::SpellsAsFlash => true,
            PlayActions::Lands => false,
        }
    }

    /// Whether the engine has a reader for this combination. A permission
    /// for the cards of an exile record can change how mana is spent. A card's own
    /// permission casts it from its graveyard or from exile without a use
    /// limit. A permission for other cards names the graveyard or the top
    /// of the library. A use limit counts casts only. A static permission
    /// keeps the mana cost and the mana rules. A granted permission states no
    /// entry term. A term changes casts, not land plays.
    #[must_use]
    pub const fn is_supported(self) -> bool {
        if matches!(
            self.terms.graveyard,
            SpellGraveyard::ExileOwnedInstantOrSorcery
        ) {
            return false;
        }
        if matches!(self.terms.graveyard, SpellGraveyard::OwnersLibraryBottom)
            && !self.bottom_grant()
        {
            return false;
        }
        if matches!(self.terms.mana, GrantMana::ColorlessAsAnyColor)
            && self.cards_tag() != Self::COLORLESS_GRANT
        {
            return false;
        }
        if matches!(self.window, PlayWindow::EachPlayersTurn)
            && !(matches!(self.cards, PlayPermissionCards::ExiledWith(_))
                && matches!(self.frequency, PlayFrequency::OnceEachTurn)
                && matches!(
                    self.actions,
                    PlayActions::Spells | PlayActions::LandsAndSpells
                )
                && !self.terms.life
                && self.terms.mana_price_code() < 3)
        {
            return false;
        }
        let keeps_mana =
            !self.terms.free && !self.terms.life && matches!(self.terms.mana, GrantMana::Normal);
        let zone = match self.cards {
            PlayPermissionCards::OwnCard => match self.zone {
                PlayZone::Graveyard | PlayZone::Exile => {
                    keeps_mana
                        && (matches!(self.zone, PlayZone::Graveyard)
                            || (matches!(self.terms.graveyard, SpellGraveyard::Unchanged)
                                && matches!(self.terms.entry, EntryTerm::None)))
                        && matches!(self.actions, PlayActions::Spells)
                        && matches!(self.frequency, PlayFrequency::Unlimited)
                }
                PlayZone::LibraryTop | PlayZone::GraveyardOrExile => false,
            },
            PlayPermissionCards::ZoneCards => match self.zone {
                PlayZone::Graveyard => keeps_mana,
                // A spell from the library top can be priced in life.
                PlayZone::LibraryTop => {
                    !self.terms.free && matches!(self.terms.mana, GrantMana::Normal)
                }
                PlayZone::Exile | PlayZone::GraveyardOrExile => false,
            },
            PlayPermissionCards::Granted => match self.zone {
                PlayZone::Exile | PlayZone::Graveyard | PlayZone::GraveyardOrExile => {
                    matches!(self.terms.entry, EntryTerm::None)
                        && !(self.terms.free && self.terms.life)
                        && match self.frequency {
                            PlayFrequency::Unlimited => true,
                            PlayFrequency::Total(uses) => uses > 0 && uses <= 253,
                            PlayFrequency::OnceEachTurn => false,
                        }
                        && match self.window {
                            PlayWindow::AnyTurn => true,
                            PlayWindow::OwnTurn | PlayWindow::EachPlayersTurn => false,
                            // A use count would be spent through a closed
                            // window.
                            PlayWindow::AttackedWithSource
                            | PlayWindow::Controls
                            | PlayWindow::CastSpell
                            | PlayWindow::LoreOnSource => {
                                matches!(self.frequency, PlayFrequency::Unlimited)
                            }
                            PlayWindow::Attacked(count) => {
                                count > 0
                                    && count <= MAXIMUM_WINDOW_ATTACKERS
                                    && matches!(self.frequency, PlayFrequency::Unlimited)
                            }
                        }
                }
                PlayZone::LibraryTop => false,
            },
            PlayPermissionCards::ExiledWith(owner) => {
                let code = self.terms.mana_price_code();
                matches!(self.zone, PlayZone::Exile)
                    && !self.terms.life
                    && match owner {
                        RecordOwner::Any => matches!(self.terms.entry, EntryTerm::None),
                        RecordOwner::NotPermitted => {
                            code == 2 && matches!(self.window, PlayWindow::EachPlayersTurn)
                        }
                        // A finality counter has one tag, without other terms.
                        RecordOwner::Permitted => code < 3 || code == Self::FINALITY_CODE,
                    }
            }
            // The mana term alone changes a cast of a marked card.
            PlayPermissionCards::Marked(mark) => {
                matches!(self.zone, PlayZone::Exile)
                    && self.terms.mana_price_code() < 3
                    && !self.terms.life
                    // "You may play a card from exile with such a counter
                    // this turn" is one use.
                    && match self.frequency {
                        PlayFrequency::Unlimited => true,
                        PlayFrequency::Total(uses) => uses == 1 && matches!(mark, ExileMark::Any),
                        PlayFrequency::OnceEachTurn => false,
                    }
                    && !matches!(self.actions, PlayActions::SpellsAsFlash)
            }
        };
        // Only a granted permission asks about the game when it is used.
        if self.window.is_gated() && !matches!(self.cards, PlayPermissionCards::Granted) {
            return false;
        }
        // Only a permission of a permanent is asked about timing.
        if matches!(self.actions, PlayActions::SpellsAsFlash)
            && !matches!(
                self.cards,
                PlayPermissionCards::ZoneCards | PlayPermissionCards::ExiledWith(_)
            )
        {
            return false;
        }
        zone && match self.frequency {
            PlayFrequency::Unlimited => true,
            // One use of a permission of a permanent can be a land play.
            PlayFrequency::OnceEachTurn => match self.actions {
                PlayActions::Spells | PlayActions::SpellsAsFlash => true,
                PlayActions::Lands | PlayActions::LandsAndSpells => matches!(
                    self.cards,
                    PlayPermissionCards::ZoneCards | PlayPermissionCards::ExiledWith(_)
                ),
            },
            // A grant counts its land plays too. A permission of a player
            // for a time has one use, which ends it.
            PlayFrequency::Total(uses) => {
                matches!(self.cards, PlayPermissionCards::Granted)
                    || uses == 1
                        && matches!(
                            self.cards,
                            PlayPermissionCards::ZoneCards
                                | PlayPermissionCards::ExiledWith(_)
                                | PlayPermissionCards::Marked(ExileMark::Any)
                        )
            }
        }
    }

    /// The operand tags in hashes and on the wire.
    #[must_use]
    pub const fn tags(self) -> [u8; 5] {
        [
            match self.zone {
                PlayZone::Graveyard => 1,
                PlayZone::Exile => 2,
                PlayZone::LibraryTop => 3,
                PlayZone::GraveyardOrExile => 4,
            },
            self.cards_tag(),
            match self.actions {
                PlayActions::Lands => 1,
                PlayActions::Spells => 2,
                PlayActions::LandsAndSpells => 3,
                PlayActions::SpellsAsFlash => 4,
            },
            match self.frequency {
                PlayFrequency::Unlimited => 1,
                PlayFrequency::OnceEachTurn => 2,
                // `is_supported` keeps the count in the tag's range.
                PlayFrequency::Total(uses) => uses.saturating_add(2),
            },
            self.window.tag(self.terms.life),
        ]
    }

    const BOTTOM_GRANT: u8 = 15;
    const COLORLESS_GRANT: u8 = 250;

    const fn bottom_grant(self) -> bool {
        matches!(self.cards, PlayPermissionCards::Granted)
            && matches!(self.zone, PlayZone::Exile)
            && matches!(self.actions, PlayActions::Spells)
            && self.terms.free
            && !self.terms.life
            && matches!(self.terms.mana, GrantMana::Normal)
            && matches!(self.terms.entry, EntryTerm::None)
    }

    /// The terms code of a finality counter with no other term.
    const FINALITY_CODE: u8 = 12;

    /// The cards and the terms in one tag. A permission without terms and a
    /// granted permission with cost terms have the tags 1 to 14; every other
    /// combination is from 16.
    const fn cards_tag(self) -> u8 {
        if matches!(
            self.terms.graveyard,
            SpellGraveyard::ExileOwnedInstantOrSorcery
        ) {
            return 0;
        }
        if matches!(self.terms.graveyard, SpellGraveyard::OwnersLibraryBottom) {
            return if self.bottom_grant() {
                Self::BOTTOM_GRANT
            } else {
                0
            };
        }
        let code = self.terms.mana_price_code();
        // Only a granted permission with no other term spends colorless mana
        // as any color.
        if matches!(self.terms.mana, GrantMana::ColorlessAsAnyColor) {
            return match self.cards {
                PlayPermissionCards::Granted if code == 0 && !self.terms.life => {
                    Self::COLORLESS_GRANT
                }
                PlayPermissionCards::OwnCard
                | PlayPermissionCards::ZoneCards
                | PlayPermissionCards::Granted
                | PlayPermissionCards::ExiledWith(_)
                | PlayPermissionCards::Marked(_) => 0,
            };
        }
        match self.cards {
            PlayPermissionCards::OwnCard if code == 0 => 1,
            PlayPermissionCards::ZoneCards if code == 0 => 2,
            PlayPermissionCards::Granted if code < 12 => 3 + code,
            // Tag 16 was noncanonical. An own-card permission without
            // terms already has tag 1.
            PlayPermissionCards::ExiledWith(RecordOwner::NotPermitted) if code == 2 => 16,
            PlayPermissionCards::ExiledWith(RecordOwner::Any) if code < 12 => 232 + code,
            PlayPermissionCards::ExiledWith(RecordOwner::Permitted) if code < 3 => 251 + code,
            PlayPermissionCards::ExiledWith(RecordOwner::Permitted)
                if code == Self::FINALITY_CODE =>
            {
                254
            }
            PlayPermissionCards::Marked(ExileMark::Owned) if code < 3 => 244 + code,
            PlayPermissionCards::Marked(ExileMark::NotOwned) if code < 3 => 247 + code,
            PlayPermissionCards::Marked(ExileMark::Any) if code == 0 => 255,
            // No reader takes an entry term here, so no tag names one.
            PlayPermissionCards::ExiledWith(_) | PlayPermissionCards::Marked(_) => 0,
            PlayPermissionCards::OwnCard => 16 + 3 * code,
            PlayPermissionCards::ZoneCards => 17 + 3 * code,
            PlayPermissionCards::Granted => 18 + 3 * code,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tags(tags: [u8; 5]) -> Option<Self> {
        let [zone, cards, actions, frequency, window] = tags;
        let zone = match zone {
            1 => PlayZone::Graveyard,
            2 => PlayZone::Exile,
            3 => PlayZone::LibraryTop,
            4 => PlayZone::GraveyardOrExile,
            _ => return None,
        };
        let (cards, code) = match cards {
            1 => (PlayPermissionCards::OwnCard, 0),
            2 => (PlayPermissionCards::ZoneCards, 0),
            3..=14 => (PlayPermissionCards::Granted, cards - 3),
            Self::COLORLESS_GRANT => (PlayPermissionCards::Granted, 2 * PlayTerms::MANA_CODES),
            232..=243 => (
                PlayPermissionCards::ExiledWith(RecordOwner::Any),
                cards - 232,
            ),
            251..=253 => (
                PlayPermissionCards::ExiledWith(RecordOwner::Permitted),
                cards - 251,
            ),
            254 => (
                PlayPermissionCards::ExiledWith(RecordOwner::Permitted),
                Self::FINALITY_CODE,
            ),
            244..=246 => (PlayPermissionCards::Marked(ExileMark::Owned), cards - 244),
            247..=249 => (
                PlayPermissionCards::Marked(ExileMark::NotOwned),
                cards - 247,
            ),
            255 => (PlayPermissionCards::Marked(ExileMark::Any), 0),
            16 => (
                PlayPermissionCards::ExiledWith(RecordOwner::NotPermitted),
                2,
            ),
            17..=231 => (
                match (cards - 16) % 3 {
                    0 => PlayPermissionCards::OwnCard,
                    1 => PlayPermissionCards::ZoneCards,
                    _ => PlayPermissionCards::Granted,
                },
                (cards - 16) / 3,
            ),
            Self::BOTTOM_GRANT => (PlayPermissionCards::Granted, PlayTerms::FREE_BOTTOM),
            0 => return None,
        };
        if code >= PlayTerms::MANA_CODES
            && !matches!(tags[1], Self::COLORLESS_GRANT | Self::BOTTOM_GRANT)
        {
            return None;
        }
        let Some(mut terms) = PlayTerms::from_code(code) else {
            return None;
        };
        let Some((window, life)) = PlayWindow::from_tag(window) else {
            return None;
        };
        terms.life = life;
        let actions = match actions {
            1 => PlayActions::Lands,
            2 => PlayActions::Spells,
            3 => PlayActions::LandsAndSpells,
            4 => PlayActions::SpellsAsFlash,
            _ => return None,
        };
        let frequency = match frequency {
            1 => PlayFrequency::Unlimited,
            2 => PlayFrequency::OnceEachTurn,
            0 => return None,
            tag => PlayFrequency::Total(tag - 2),
        };
        let permission = Self {
            zone,
            cards,
            actions,
            frequency,
            window,
            terms,
        };
        // One tag names one combination.
        if permission.cards_tag() != tags[1]
            || (tags[1] == 16 || matches!(window, PlayWindow::EachPlayersTurn))
                && !permission.is_supported()
        {
            return None;
        }
        Some(permission)
    }
}

#[cfg(test)]
#[path = "play_permission_code_tests.rs"]
mod code_tests;
