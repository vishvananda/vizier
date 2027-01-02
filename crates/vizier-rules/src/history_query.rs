//! The recorded public events of this turn that a count reads.
//!
//! The rules history records one public fact for each move of an object, a
//! cast being the move of a spell to the stack, and one for the first time
//! each turn that a permanent is declared as an attacker. The fact of a
//! departure says whether it was a sacrifice. A query names the
//! events it reads and the number it makes from them; an object predicate
//! then selects among them. It also records each damage dealt, whose amount
//! one object's read sums, and for each one what its source was.

use crate::{
    ObjectNumber, ObjectPredicate, ObjectQuality, ObjectStateFact, SharedQuality, SharedWith,
};

/// A zone as a rules history fact names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HistoryZone {
    Library,
    Hand,
    Graveyard,
    Battlefield,
    Stack,
    Exile,
    Command,
    Ante,
}

impl HistoryZone {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Library => 1,
            Self::Hand => 2,
            Self::Graveyard => 3,
            Self::Battlefield => 4,
            Self::Stack => 5,
            Self::Exile => 6,
            Self::Command => 7,
            Self::Ante => 8,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Library),
            2 => Some(Self::Hand),
            3 => Some(Self::Graveyard),
            4 => Some(Self::Battlefield),
            5 => Some(Self::Stack),
            6 => Some(Self::Exile),
            7 => Some(Self::Command),
            8 => Some(Self::Ante),
            _ => None,
        }
    }
}

/// The recorded events that a query reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HistoryEvent {
    /// A change of zone. A spell cast this turn is a move to the stack; "from
    /// your hand" is a move from the caster's own hand.
    Move {
        /// The zone left, or any zone and a created token.
        from: Option<HistoryZone>,
        /// The zone entered, or any zone.
        to: Option<HistoryZone>,
        /// A zone the move did not leave: "from anywhere other than".
        except: Option<HistoryZone>,
    },
    /// The creation of a token on the battlefield. A token that was a copy of
    /// a permanent spell was not created (rule 608.3f).
    Creation,
    /// A permanent's first declaration as an attacker this turn. A permanent
    /// put onto the battlefield attacking never attacked (rule 508.4).
    Attack,
    /// A permanent's first declaration as an attacker this turn, of those
    /// that were declared to attack one player this turn (rule 508.3e). The
    /// last input is that player.
    AttackOnPlayer,
    /// A declaration as an attacker in the present combat (rule 508.1). The
    /// record goes as the combat ends.
    CombatAttack,
    /// Damage dealt to an object, by any source (rule 120.3). The record
    /// keeps the recipient's identity, so the predicate names one object.
    DamageTaken,
    /// A permanent sacrificed by its controller, as it last was on the
    /// battlefield (rules 701.21a, 603.10a).
    Sacrifice,
    /// One damage that one source dealt to one recipient. The predicate
    /// reads the source as it was when it dealt it (rules 120.3, 608.2h).
    DamageDealt {
        /// Combat damage, other damage, or any.
        combat: Option<bool>,
        source: DamageSourceRole,
        to: DamagedRole,
    },
}

/// What the source of a recorded damage had to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageSourceRole {
    Any,
    Permanent,
    Spell,
}

impl DamageSourceRole {
    const fn tag(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::Permanent => 1,
            Self::Spell => 2,
        }
    }

    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Any),
            1 => Some(Self::Permanent),
            2 => Some(Self::Spell),
            _ => None,
        }
    }
}

/// Who a recorded damage had to be dealt to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamagedRole {
    /// Any player or object.
    Anything,
    /// Any player.
    AnyPlayer,
    /// The player that the last input names.
    ThePlayer,
}

impl DamagedRole {
    const fn tag(self) -> u8 {
        match self {
            Self::Anything => 0,
            Self::AnyPlayer => 1,
            Self::ThePlayer => 2,
        }
    }

    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Anything),
            1 => Some(Self::AnyPlayer),
            2 => Some(Self::ThePlayer),
            _ => None,
        }
    }
}

/// The number that a query makes from the events it selects. No event makes
/// zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HistoryReduction {
    Count,
    /// The sum of one characteristic of the recorded objects.
    Total(ObjectNumber),
    /// The greatest value of one characteristic of the recorded objects.
    Greatest(ObjectNumber),
    /// How many different card types the recorded objects have.
    CardTypes,
    /// The amount of the selected damage.
    Amount,
    /// The place of one spell among the selected casts, counted from one in
    /// the order they were cast. The last input names the spell, or the
    /// permanent it became. A spell that is not one of them makes zero.
    Position,
    /// How many different sources dealt the selected damage.
    DistinctSources,
    /// The most damage among the selected that one source dealt.
    MostFromOneSource,
}

/// One read of this turn's history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HistoryMoveQuery {
    pub event: HistoryEvent,
    pub reduction: HistoryReduction,
}

impl HistoryMoveQuery {
    /// Whether the records that the query reads can answer `predicate`. A move
    /// to the stack is a cast, whose record also keeps the spell's keywords,
    /// its names and whether it was kicked or cast face down (rules 601.2i and
    /// 608.2i). The record of a permanent that arrived or left keeps its
    /// keywords, and the one of a departure also whether it was modified
    /// (rules 603.10a and 700.9).
    #[must_use]
    pub fn answers(self, predicate: &ObjectPredicate) -> bool {
        let cast = matches!(
            self.event,
            HistoryEvent::Move {
                to: Some(HistoryZone::Stack),
                ..
            }
        );
        // A permanent can enter face down as much as a spell can be cast so
        // (rules 708.3 and 708.4).
        let entry = matches!(
            self.event,
            HistoryEvent::Move {
                to: Some(HistoryZone::Battlefield),
                ..
            }
        );
        let kept = if cast {
            Kept::Cast
        } else if self.leaves_battlefield() {
            Kept::Departure
        } else if matches!(self.event, HistoryEvent::Sacrifice) {
            Kept::Sacrifice
        } else if entry {
            Kept::Arrival
        } else if matches!(self.event, HistoryEvent::Creation) {
            Kept::Creation
        } else {
            Kept::Common
        };
        recorded(predicate, kept)
    }

    /// A departure from the battlefield, which reads the permanent as it last
    /// was there (rule 603.10a).
    #[must_use]
    pub const fn leaves_battlefield(self) -> bool {
        self.looks_back()
            && matches!(
                self.event,
                HistoryEvent::Move {
                    from: Some(HistoryZone::Battlefield),
                    ..
                }
            )
    }

    /// The count of the moves from `from` to `to`.
    #[must_use]
    pub const fn moves(from: Option<HistoryZone>, to: Option<HistoryZone>) -> Self {
        Self {
            event: HistoryEvent::Move {
                from,
                to,
                except: None,
            },
            reduction: HistoryReduction::Count,
        }
    }

    /// Leaving the battlefield or a graveyard reads the object as it last was
    /// there (rule 603.10a). Every other move reads it where it arrived, and
    /// so do an entry and a cast from a graveyard.
    #[must_use]
    pub const fn looks_back(self) -> bool {
        matches!(self.event, HistoryEvent::Sacrifice)
            || matches!(
                self.event,
                HistoryEvent::Move {
                    from: Some(HistoryZone::Battlefield | HistoryZone::Graveyard),
                    to,
                    ..
                } if !matches!(to, Some(HistoryZone::Battlefield | HistoryZone::Stack))
            )
    }

    /// Whether the objects this query reads are public. An object that arrived
    /// in a hand or a library has no public characteristics.
    #[must_use]
    pub const fn is_public(self) -> bool {
        match self.event {
            HistoryEvent::Creation
            | HistoryEvent::Attack
            | HistoryEvent::AttackOnPlayer
            | HistoryEvent::CombatAttack
            | HistoryEvent::DamageTaken
            | HistoryEvent::DamageDealt { .. }
            | HistoryEvent::Sacrifice => true,
            HistoryEvent::Move { to, .. } => {
                self.looks_back()
                    || matches!(
                        to,
                        Some(
                            HistoryZone::Battlefield
                                | HistoryZone::Graveyard
                                | HistoryZone::Exile
                                | HistoryZone::Stack
                        )
                    )
            }
        }
    }

    /// The zones of a plain count of moves, which keeps the encoding of
    /// operation 45. Every other query takes `tags`.
    #[must_use]
    pub fn plain_moves(self) -> Option<(Option<HistoryZone>, Option<HistoryZone>)> {
        if let HistoryEvent::Move {
            from,
            to,
            except: None,
        } = self.event
            && matches!(self.reduction, HistoryReduction::Count)
        {
            return Some((from, to));
        }
        None
    }

    /// The bytes that name this query in the catalog encoding and the program
    /// hash: event, from, to, except, reduction and characteristic.
    #[must_use]
    pub const fn tags(self) -> [u8; 6] {
        const fn zone(zone: Option<HistoryZone>) -> u8 {
            match zone {
                Some(zone) => zone.tag(),
                None => 0,
            }
        }
        let (event, from, to, except) = match self.event {
            HistoryEvent::Move { from, to, except } => (1, zone(from), zone(to), zone(except)),
            HistoryEvent::Creation => (2, 0, 0, 0),
            HistoryEvent::Attack => (3, 0, 0, 0),
            HistoryEvent::CombatAttack => (7, 0, 0, 0),
            HistoryEvent::AttackOnPlayer => (8, 0, 0, 0),
            HistoryEvent::DamageTaken => (4, 0, 0, 0),
            HistoryEvent::Sacrifice => (5, 0, 0, 0),
            HistoryEvent::DamageDealt { combat, source, to } => {
                let combat = match combat {
                    None => 0,
                    Some(true) => 1,
                    Some(false) => 2,
                };
                (6, combat, source.tag(), to.tag())
            }
        };
        let (reduction, number) = match self.reduction {
            HistoryReduction::Count => (1, 0),
            HistoryReduction::Total(number) => (2, number.tag()),
            HistoryReduction::Greatest(number) => (3, number.tag()),
            HistoryReduction::CardTypes => (4, 0),
            HistoryReduction::Amount => (5, 0),
            HistoryReduction::Position => (6, 0),
            HistoryReduction::DistinctSources => (7, 0),
            HistoryReduction::MostFromOneSource => (8, 0),
        };
        [event, from, to, except, reduction, number]
    }

    /// Damage has an amount and a source, and no other event does. The
    /// damage that one object took has only an amount. Only casts have a
    /// position.
    #[must_use]
    pub const fn pairs(self) -> bool {
        match self.reduction {
            HistoryReduction::Count => !matches!(self.event, HistoryEvent::DamageTaken),
            HistoryReduction::Amount => matches!(
                self.event,
                HistoryEvent::DamageTaken | HistoryEvent::DamageDealt { .. }
            ),
            HistoryReduction::DistinctSources | HistoryReduction::MostFromOneSource => {
                matches!(self.event, HistoryEvent::DamageDealt { .. })
            }
            HistoryReduction::Total(number) | HistoryReduction::Greatest(number) => {
                !number.requires_literal_comparison()
                    && !matches!(
                        self.event,
                        HistoryEvent::DamageTaken | HistoryEvent::DamageDealt { .. }
                    )
            }
            HistoryReduction::CardTypes => !matches!(
                self.event,
                HistoryEvent::DamageTaken | HistoryEvent::DamageDealt { .. }
            ),
            HistoryReduction::Position => matches!(
                self.event,
                HistoryEvent::Move {
                    to: Some(HistoryZone::Stack),
                    ..
                }
            ),
        }
    }

    /// The query that `tags` names. Bytes that no query produces are refused.
    #[must_use]
    pub fn from_tags(tags: [u8; 6]) -> Option<Self> {
        let [event, from, to, except, reduction, number] = tags;
        let zone = |tag: u8| {
            if tag == 0 {
                Some(None)
            } else {
                HistoryZone::from_tag(tag).map(Some)
            }
        };
        let event = match event {
            1 => HistoryEvent::Move {
                from: zone(from)?,
                to: zone(to)?,
                except: zone(except)?,
            },
            2 => HistoryEvent::Creation,
            3 => HistoryEvent::Attack,
            4 => HistoryEvent::DamageTaken,
            5 => HistoryEvent::Sacrifice,
            7 => HistoryEvent::CombatAttack,
            8 => HistoryEvent::AttackOnPlayer,
            6 => HistoryEvent::DamageDealt {
                combat: match from {
                    0 => None,
                    1 => Some(true),
                    2 => Some(false),
                    _ => return None,
                },
                source: DamageSourceRole::from_tag(to)?,
                to: DamagedRole::from_tag(except)?,
            },
            _ => return None,
        };
        let reduction = match reduction {
            1 => HistoryReduction::Count,
            2 => HistoryReduction::Total(ObjectNumber::from_tag(number)?),
            3 => HistoryReduction::Greatest(ObjectNumber::from_tag(number)?),
            4 => HistoryReduction::CardTypes,
            5 => HistoryReduction::Amount,
            6 => HistoryReduction::Position,
            7 => HistoryReduction::DistinctSources,
            8 => HistoryReduction::MostFromOneSource,
            _ => return None,
        };
        let query = Self { event, reduction };
        (query.tags() == tags && query.pairs()).then_some(query)
    }
}

/// Whether a predicate asks for a trait of a permanent that only some
/// releases keep with its moves: a keyword, or that it was modified.
#[must_use]
pub fn reads_moved_traits(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::Keyword(_) | ObjectPredicate::Modified
    ) || predicate.children().iter().any(reads_moved_traits)
}

/// What the records of one event keep.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    /// Only the characteristics that every record has.
    Common,
    /// Also the keywords, the names and some states of the spell.
    Cast,
    /// Also the keywords of the permanent, and whether it was face down.
    Arrival,
    /// Also the keywords of the new token.
    Creation,
    /// Also the keywords of the permanent, and whether it was modified.
    Sacrifice,
    /// Also the names of the permanent, beside what a sacrifice keeps.
    Departure,
}

/// Whether the record of every move can answer every atom of `predicate`. A
/// move keeps no keyword, counter, combat state, tapped state, other state or
/// name. The record of a cast keeps the names of the spell (rule 201.2a).
#[must_use]
pub fn history_predicate(predicate: &ObjectPredicate) -> bool {
    recorded(predicate, Kept::Common)
}

fn recorded(predicate: &ObjectPredicate, kept: Kept) -> bool {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            members.iter().all(|member| recorded(member, kept))
        }
        ObjectPredicate::Not(member) => recorded(member, kept),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::OwnedBy(_) | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Token => true,
        // Records do not retain current controller zone counts or these
        // characteristics.
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::ManaValue
            | ObjectNumber::ColorCount
            | ObjectNumber::PowerPlusToughness => true,
            ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        },
        ObjectPredicate::Keyword(_) => kept != Kept::Common,
        ObjectPredicate::CardName(_) => matches!(kept, Kept::Cast | Kept::Departure),
        ObjectPredicate::Shares {
            quality: SharedQuality::Of(ObjectQuality::Name),
            with: SharedWith::Object | SharedWith::AnyOf,
            ..
        } => kept == Kept::Cast,
        ObjectPredicate::State(fact) => {
            kept == Kept::Cast
                && matches!(fact, ObjectStateFact::Kicked | ObjectStateFact::FaceDown)
                || kept == Kept::Arrival && matches!(fact, ObjectStateFact::FaceDown)
        }
        ObjectPredicate::Modified => matches!(kept, Kept::Departure | Kept::Sacrifice),
        ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        // A recorded move does not keep the choice of another object.
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        // A recorded move keeps no card representation and no chosen name.
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        // A recorded move does not keep the host of an attachment or who was
        // the monarch.
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::ControlledByMonarch
        // A recorded move does not keep a name, a keyword family or an attack.
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        // A recorded move does not keep the payment.
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}
