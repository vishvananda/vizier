//! The record of the perpetual changes that a card keeps as it changes zones.
//!
//! No rule of the Comprehensive Rules covers these digital changes. A change
//! is a designation of a reserved kind on the object of the card. A zone
//! change gives its successor the same rows, so the record follows the card,
//! and the layers read it as effects with the timestamps of the rows. A card
//! without a change has no row and costs nothing.
//!
//! The record has one row for each number, one row for each keyword, type and
//! color, and one row for each instance of a granted ability.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, CardTypeId, KeywordAbilityId, SubtypeId};

use super::{
    Color, DesignationKindId, DesignationOccurrenceId, DesignationSet, DesignationState, Duration,
    GameInt, PowerToughnessDelta, RuleTag, RulesSource, Timestamp, TypedValue,
};

/// The kind of every row of a perpetual change.
pub(crate) const PERPETUAL: DesignationKindId = DesignationKindId(43);
/// The kind of a row of what a permanent became as it entered. It lasts as
/// long as the permanent, so no later object carries it, and the layers read
/// it as they read the record.
pub(crate) const ENTRY_FORM: DesignationKindId = DesignationKindId(614_001);
/// The source of every row: the rows name no object that could depart.
pub(crate) const RULE: RuleTag = RuleTag(900_043);

const POWER: u16 = 0;
const TOUGHNESS: u16 = 1;
const GENERIC_COST: u16 = 2;
const KEYWORD: u16 = 3;
const ANY_MANA: u16 = 4;
const BASE_POWER: u16 = 5;
const BASE_TOUGHNESS: u16 = 6;
const ADD_CARD_TYPE: u16 = 7;
const SET_CARD_TYPE: u16 = 8;
const SUBTYPE: u16 = 9;
const ADD_COLOR: u16 = 10;
const SET_COLOR: u16 = 11;
const LOSES_ALL: u16 = 12;
const LOSES_KEYWORD: u16 = 13;
const ABILITY: u16 = 14;
const LOSES_DOUBLE_TEAM: u16 = 15;
/// What intensify added to the starting intensity of the card.
const INTENSITY: u16 = 16;

/// The rows take identities that no other designation of an object starts at.
pub(crate) const FIRST_ID: u64 = 1 << 63;

/// One change that a resolving effect gives a card for the rest of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PerpetualChange {
    PowerToughness {
        power: GameInt,
        toughness: GameInt,
    },
    Keyword(KeywordAbilityId),
    /// Mana of any type may be spent to cast the card.
    AnyManaToCast,
    /// What the card's spell costs more (positive) or less, in generic mana.
    GenericCost(GameInt),
    BasePower(GameInt),
    BaseToughness(GameInt),
    /// Card types that the card gains, or that replace its card types.
    CardTypes {
        set: bool,
        types: [Option<CardTypeId>; 5],
    },
    Subtype(SubtypeId),
    /// Colors that the card gains, or that replace its colors, in the order
    /// of [`Color::ALL`].
    Colors {
        set: bool,
        colors: [bool; 5],
    },
    LoseAllAbilities,
    LoseKeyword(KeywordAbilityId),
    /// The card lost its double team abilities as it used one.
    LoseDoubleTeam,
    /// A quoted ability. Each grant is an instance of its own (rule 113.2c).
    Ability(AbilityDefId),
    /// The card intensifies by this much.
    Intensify(GameInt),
}

impl PerpetualChange {
    /// Adds this change to the rows of one object. `None` is a number that
    /// does not fit.
    pub(crate) fn record(self, rows: &mut DesignationSet, at: Timestamp) -> Option<()> {
        match self {
            Self::PowerToughness { power, toughness } => {
                add(rows, PERPETUAL, POWER, power, at)?;
                add(rows, PERPETUAL, TOUGHNESS, toughness, at)
            }
            Self::GenericCost(amount) => add(rows, PERPETUAL, GENERIC_COST, amount, at),
            Self::Intensify(amount) => add(rows, PERPETUAL, INTENSITY, amount, at),
            Self::AnyManaToCast => mark(rows, ANY_MANA, TypedValue::Bool(true), at),
            // The newest grant or removal decides what the other leaves
            // (rule 613.7).
            Self::Keyword(keyword) => mark(rows, KEYWORD, TypedValue::KeywordAbility(keyword), at),
            Self::LoseKeyword(keyword) => {
                mark(rows, LOSES_KEYWORD, TypedValue::KeywordAbility(keyword), at)
            }
            Self::LoseAllAbilities => mark(rows, LOSES_ALL, TypedValue::Bool(true), at),
            Self::LoseDoubleTeam => mark(rows, LOSES_DOUBLE_TEAM, TypedValue::Bool(true), at),
            Self::Ability(ability) => push(
                rows,
                PERPETUAL,
                ABILITY,
                TypedValue::AbilityDefinition(ability),
                at,
            ),
            Self::BasePower(power) => replace(rows, BASE_POWER, power, at),
            Self::BaseToughness(toughness) => replace(rows, BASE_TOUGHNESS, toughness, at),
            Self::Subtype(subtype) => mark(rows, SUBTYPE, TypedValue::CreatureType(subtype), at),
            Self::CardTypes { set, types } => {
                if set {
                    rows.retain(|row| {
                        !is_record(row.kind) || !matches!(row.slot, ADD_CARD_TYPE | SET_CARD_TYPE)
                    });
                }
                let slot = if set { SET_CARD_TYPE } else { ADD_CARD_TYPE };
                for card_type in types.into_iter().flatten() {
                    mark(rows, slot, TypedValue::CardType(card_type), at)?;
                }
                Some(())
            }
            Self::Colors { set, colors } => {
                if set {
                    rows.retain(|row| {
                        !is_record(row.kind) || !matches!(row.slot, ADD_COLOR | SET_COLOR)
                    });
                }
                let slot = if set { SET_COLOR } else { ADD_COLOR };
                for (color, _) in Color::ALL.into_iter().zip(colors).filter(|(_, on)| *on) {
                    mark(rows, slot, TypedValue::Color(color), at)?;
                }
                Some(())
            }
        }
    }
}

/// One row for a value: a repeated change moves it to the new time.
fn mark(rows: &mut DesignationSet, slot: u16, value: TypedValue, at: Timestamp) -> Option<()> {
    if let Some(row) = rows
        .iter_mut()
        .find(|row| row.kind == PERPETUAL && row.slot == slot && row.value == value)
    {
        row.created_at = at;
        Some(())
    } else {
        push(rows, PERPETUAL, slot, value, at)
    }
}

/// One row for a number that the newest change sets.
fn replace(rows: &mut DesignationSet, slot: u16, value: GameInt, at: Timestamp) -> Option<()> {
    let value = TypedValue::Integer(value);
    if let Some(row) = rows
        .iter_mut()
        .find(|row| row.kind == PERPETUAL && row.slot == slot)
    {
        row.value = value;
        row.created_at = at;
        Some(())
    } else {
        push(rows, PERPETUAL, slot, value, at)
    }
}

fn add(
    rows: &mut DesignationSet,
    kind: DesignationKindId,
    slot: u16,
    amount: GameInt,
    at: Timestamp,
) -> Option<()> {
    if amount == GameInt::new(0) {
        return Some(());
    }
    let Some(row) = rows
        .iter_mut()
        .find(|row| row.kind == kind && row.slot == slot)
    else {
        return push(rows, kind, slot, TypedValue::Integer(amount), at);
    };
    let TypedValue::Integer(total) = row.value else {
        return None;
    };
    row.value = TypedValue::Integer(total.checked_add(amount).ok()?);
    row.created_at = at;
    Some(())
}

fn push(
    rows: &mut DesignationSet,
    kind: DesignationKindId,
    slot: u16,
    value: TypedValue,
    at: Timestamp,
) -> Option<()> {
    let id = rows
        .iter()
        .map(|row| row.id.0)
        .max()
        .map_or(Some(FIRST_ID), |id| {
            id.checked_add(1).map(|id| id.max(FIRST_ID))
        })?;
    rows.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind,
        slot,
        value,
        source: RulesSource::Rule(RULE),
        created_at: at,
        duration: Duration::Permanent,
    });
    Some(())
}

/// Add to the rows of an entering permanent what it becomes.
pub(crate) fn record_entry_form(
    rows: &mut DesignationSet,
    card_types: &[CardTypeId],
    subtype: Option<SubtypeId>,
    base: Option<(GameInt, GameInt)>,
    at: Timestamp,
) -> Option<()> {
    for card_type in card_types {
        let value = TypedValue::CardType(*card_type);
        push(rows, ENTRY_FORM, ADD_CARD_TYPE, value, at)?;
    }
    if let Some(subtype) = subtype {
        let value = TypedValue::CreatureType(subtype);
        push(rows, ENTRY_FORM, SUBTYPE, value, at)?;
    }
    if let Some((power, toughness)) = base {
        push(rows, ENTRY_FORM, BASE_POWER, TypedValue::Integer(power), at)?;
        let value = TypedValue::Integer(toughness);
        push(rows, ENTRY_FORM, BASE_TOUGHNESS, value, at)?;
    }
    Some(())
}

/// Whether a designation is a row that an entry form writes.
pub(crate) fn is_entry_form(row: &DesignationState) -> bool {
    row.source == RulesSource::Rule(RULE)
        && row.duration == Duration::Permanent
        && admits_entry_form(row.kind, row.slot, &row.value)
}

/// Whether an entry form writes a row of this kind, slot and value.
pub(crate) fn admits_entry_form<O, C>(
    kind: DesignationKindId,
    slot: u16,
    value: &TypedValue<O, C>,
) -> bool {
    let written = match value {
        TypedValue::CardType(_) => slot == ADD_CARD_TYPE,
        TypedValue::CreatureType(_) => slot == SUBTYPE,
        TypedValue::Integer(_) => matches!(slot, BASE_POWER | BASE_TOUGHNESS),
        TypedValue::Player(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::Rule(_)
        | TypedValue::Color(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::Bool(_) => false,
    };
    kind == ENTRY_FORM && written
}

/// Whether the layers read a row of this kind.
fn layered(kind: DesignationKindId) -> bool {
    kind == PERPETUAL || kind == ENTRY_FORM
}

/// Whether a designation of this kind belongs to the record.
pub(crate) fn is_record(kind: DesignationKindId) -> bool {
    kind == PERPETUAL
}

/// Whether the record can hold this value in this slot. A recipient graph
/// states rows as data, so a root admits no other.
pub(crate) fn admits<O, C>(slot: u16, value: &TypedValue<O, C>) -> bool {
    match value {
        TypedValue::Integer(_) => matches!(
            slot,
            POWER | TOUGHNESS | GENERIC_COST | BASE_POWER | BASE_TOUGHNESS | INTENSITY
        ),
        TypedValue::KeywordAbility(_) => matches!(slot, KEYWORD | LOSES_KEYWORD),
        TypedValue::Bool(set) => *set && matches!(slot, ANY_MANA | LOSES_ALL | LOSES_DOUBLE_TEAM),
        TypedValue::CardType(_) => matches!(slot, ADD_CARD_TYPE | SET_CARD_TYPE),
        TypedValue::CreatureType(_) => slot == SUBTYPE,
        TypedValue::Color(_) => matches!(slot, ADD_COLOR | SET_COLOR),
        TypedValue::AbilityDefinition(_) => slot == ABILITY,
        TypedValue::Player(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::Rule(_) => false,
    }
}

/// The rows of a successor object: what it enters with, and the record of the
/// object it was.
pub(crate) fn carried(previous: &DesignationSet, mut entering: DesignationSet) -> DesignationSet {
    entering.extend(previous.iter().filter(|row| is_record(row.kind)).cloned());
    entering
}

fn number(rows: &DesignationSet, kind: DesignationKindId, slot: u16) -> Option<GameInt> {
    rows.iter()
        .find(|row| row.kind == kind && row.slot == slot)
        .and_then(|row| {
            if let TypedValue::Integer(value) = row.value {
                Some(value)
            } else {
                None
            }
        })
}

/// The power and toughness that the record adds (layer 7c).
pub(crate) fn power_toughness(rows: &DesignationSet) -> Option<PowerToughnessDelta> {
    let power = number(rows, PERPETUAL, POWER);
    let toughness = number(rows, PERPETUAL, TOUGHNESS);
    (power.is_some() || toughness.is_some()).then(|| PowerToughnessDelta {
        power: power.unwrap_or(GameInt::new(0)),
        toughness: toughness.unwrap_or(GameInt::new(0)),
    })
}

/// One change of the record to abilities (layer 6), in the order in which
/// the layer applies changes of one time: removals first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AbilityChange {
    LoseAll,
    Lose(KeywordAbilityId),
    LoseDoubleTeam,
    Grant(KeywordAbilityId),
    GrantAbility(AbilityDefId),
}

/// The ability changes of the record, each with its timestamp.
pub(crate) fn ability_changes(
    rows: &DesignationSet,
) -> impl Iterator<Item = (Timestamp, AbilityChange)> {
    rows.iter()
        .filter(|row| row.kind == PERPETUAL)
        .filter_map(|row| {
            let change = match (row.slot, &row.value) {
                (LOSES_ALL, TypedValue::Bool(true)) => AbilityChange::LoseAll,
                (LOSES_DOUBLE_TEAM, TypedValue::Bool(true)) => AbilityChange::LoseDoubleTeam,
                (LOSES_KEYWORD, TypedValue::KeywordAbility(keyword)) => {
                    AbilityChange::Lose(*keyword)
                }
                (KEYWORD, TypedValue::KeywordAbility(keyword)) => AbilityChange::Grant(*keyword),
                (ABILITY, TypedValue::AbilityDefinition(ability)) => {
                    AbilityChange::GrantAbility(*ability)
                }
                _ => return None,
            };
            Some((row.created_at, change))
        })
}

/// The quoted abilities that the record grants and no later loss of all
/// abilities takes, one for each instance.
pub(crate) fn granted_abilities(rows: &DesignationSet) -> impl Iterator<Item = AbilityDefId> {
    let lost = lost_all_abilities(rows);
    ability_changes(rows).filter_map(move |(time, change)| match change {
        AbilityChange::GrantAbility(ability) if lost.is_none_or(|lost| time > lost) => {
            Some(ability)
        }
        AbilityChange::GrantAbility(_)
        | AbilityChange::Grant(_)
        | AbilityChange::LoseAll
        | AbilityChange::Lose(_)
        | AbilityChange::LoseDoubleTeam => None,
    })
}

/// The keywords that the record grants, each with its timestamp.
pub(crate) fn keywords(
    rows: &DesignationSet,
) -> impl Iterator<Item = (Timestamp, KeywordAbilityId)> {
    ability_changes(rows).filter_map(|(time, change)| match change {
        AbilityChange::Grant(keyword) => Some((time, keyword)),
        AbilityChange::LoseAll
        | AbilityChange::Lose(_)
        | AbilityChange::LoseDoubleTeam
        | AbilityChange::GrantAbility(_) => None,
    })
}

/// The newest time at which the card lost all abilities.
pub(crate) fn lost_all_abilities(rows: &DesignationSet) -> Option<Timestamp> {
    ability_changes(rows)
        .filter(|(_, change)| *change == AbilityChange::LoseAll)
        .map(|(time, _)| time)
        .max()
}

/// One change of the record to types (layer 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeChange {
    /// The card types of the newest set, which replaces the others.
    SetCardTypes([Option<CardTypeId>; 5]),
    AddCardType(CardTypeId),
    AddSubtype(SubtypeId),
}

/// The type changes of the record, in the order of their timestamps. The
/// card types of one set are one change.
pub(crate) fn type_changes(rows: &DesignationSet) -> Vec<(Timestamp, TypeChange)> {
    let mut changes = Vec::new();
    let mut set = [None; 5];
    let mut set_at = None;
    for row in rows.iter().filter(|row| layered(row.kind)) {
        match (row.slot, &row.value) {
            (SET_CARD_TYPE, TypedValue::CardType(card_type)) => {
                if let Some(place) = set.iter_mut().find(|place| place.is_none()) {
                    *place = Some(*card_type);
                }
                set_at = set_at.max(Some(row.created_at));
            }
            (ADD_CARD_TYPE, TypedValue::CardType(card_type)) => {
                changes.push((row.created_at, TypeChange::AddCardType(*card_type)));
            }
            (SUBTYPE, TypedValue::CreatureType(subtype)) => {
                changes.push((row.created_at, TypeChange::AddSubtype(*subtype)));
            }
            _ => {}
        }
    }
    if let Some(at) = set_at {
        changes.push((at, TypeChange::SetCardTypes(set)));
    }
    // A set applies before an addition of the same instruction.
    changes.sort_by_key(|(time, change)| (*time, !matches!(change, TypeChange::SetCardTypes(_))));
    changes
}

/// One change of the record to colors (layer 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColorChange {
    /// Whether the colors replace the colors of the card.
    pub(crate) set: bool,
    /// In the order of [`Color::ALL`].
    pub(crate) colors: [bool; 5],
}

/// The color changes of the record, in the order of their timestamps.
pub(crate) fn color_changes(rows: &DesignationSet) -> Vec<(Timestamp, ColorChange)> {
    let mut changes = Vec::new();
    let mut set = [false; 5];
    let mut set_at = None;
    for row in rows.iter().filter(|row| row.kind == PERPETUAL) {
        let TypedValue::Color(color) = row.value else {
            continue;
        };
        let one = Color::ALL.map(|each| each == color);
        if row.slot == SET_COLOR {
            set = std::array::from_fn(|index| set[index] || one[index]);
            set_at = set_at.max(Some(row.created_at));
        } else if row.slot == ADD_COLOR {
            changes.push((
                row.created_at,
                ColorChange {
                    set: false,
                    colors: one,
                },
            ));
        }
    }
    if let Some(at) = set_at {
        changes.push((
            at,
            ColorChange {
                set: true,
                colors: set,
            },
        ));
    }
    changes.sort_by_key(|(time, change)| (*time, !change.set));
    changes
}

/// The base power and base toughness that the record sets (layer 7b), each
/// with its timestamp.
pub(crate) fn base_power(rows: &DesignationSet) -> Option<(Timestamp, GameInt)> {
    stamped(rows, BASE_POWER)
}

pub(crate) fn base_toughness(rows: &DesignationSet) -> Option<(Timestamp, GameInt)> {
    stamped(rows, BASE_TOUGHNESS)
}

fn stamped(rows: &DesignationSet, slot: u16) -> Option<(Timestamp, GameInt)> {
    let row = rows
        .iter()
        .filter(|row| layered(row.kind) && row.slot == slot)
        .max_by_key(|row| row.created_at)?;
    let TypedValue::Integer(value) = row.value else {
        return None;
    };
    Some((row.created_at, value))
}

/// What the card's spell costs more or less in generic mana.
pub(crate) fn generic_cost(rows: &DesignationSet) -> GameInt {
    number(rows, PERPETUAL, GENERIC_COST).unwrap_or(GameInt::new(0))
}

/// What intensify added to the card.
pub(crate) fn intensity(rows: &DesignationSet) -> GameInt {
    number(rows, PERPETUAL, INTENSITY).unwrap_or(GameInt::new(0))
}

/// Whether mana of any type may be spent to cast the card.
pub(crate) fn any_mana_to_cast(rows: &DesignationSet) -> bool {
    rows.iter()
        .any(|row| row.kind == PERPETUAL && row.slot == ANY_MANA)
}
