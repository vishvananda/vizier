//! Object predicates: `SelectMatching` keeps the members of a set that
//! satisfy one, and target legality checks one against a chosen object.
//! Each member is visited once and each atom answers one query;
//! connectives short-circuit.

use vizier_content_magic::{
    BasicLandType, ColorSet, ManaColor, PermanentType, RegionCardType, SubtypeId, Supertype,
};
use vizier_core::PlayerId;
use vizier_rules::{
    CastZone, CastZoneOwner, EntryValueKind, ObjectPredicate, Register, StackFact, TargetedPlayers,
    ValueType,
};

use super::{
    EvaluationError, RegisterFile, RuntimeLookup, RuntimeQueries, RuntimeValue, granted_keyword,
    object_set_value, player_value, shared_values,
};
use crate::state::{
    Color, MagicState, ObjectReference, ObjectState, TextWordSubstitution, TypedValue,
};

#[path = "evaluator_present_values.rs"]
mod present_values;

type CardNames =
    std::collections::BTreeMap<vizier_core::Hash256, Option<vizier_content_magic::CardNameId>>;

type SetMembers = std::collections::BTreeMap<u16, std::collections::BTreeSet<ObjectReference>>;

/// A value an input atom of a predicate reads.
#[derive(Debug, Clone, Copy)]
pub enum PredicateInput<'a> {
    Object(&'a ObjectReference),
    /// A source whose only admitted read is its creature type choice. A
    /// recipient can supply this public fact without a native object ID.
    SourceCreatureType(Option<SubtypeId>),
    /// A set that an earlier instruction of the program computed.
    Objects(&'a [ObjectReference]),
    Player(PlayerId),
    Subtype(SubtypeId),
    SubtypeName(&'a str),
    Subtypes(&'a [SubtypeId]),
    Int(i64),
    Color(ManaColor),
    CardName(vizier_content_magic::CardNameId),
}

/// What an object chose as it entered, as a predicate compares it with a
/// tested object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChosenQuality {
    Color(ManaColor),
    CreatureType(SubtypeId),
    BasicLandType(BasicLandType),
    CardType(RegionCardType),
    CardName(vizier_content_magic::CardNameId),
    /// A mana value with this remainder by two.
    ManaValueParity(i64),
}

pub const fn chosen_color(color: Color) -> ManaColor {
    match color {
        Color::White => ManaColor::White,
        Color::Blue => ManaColor::Blue,
        Color::Black => ManaColor::Black,
        Color::Red => ManaColor::Red,
        Color::Green => ManaColor::Green,
    }
}

/// The recorded choice of this kind on `object`, live or last known.
pub fn chosen_quality_with(
    state: &MagicState,
    object: &ObjectState,
    kind: EntryValueKind,
    region_card_type_id: impl Fn(RegionCardType) -> Option<vizier_content_magic::CardTypeId>,
) -> Option<ChosenQuality> {
    let value = crate::state::characteristics::entry_choice(state, object, kind)?;
    if kind == EntryValueKind::Parity
        && let TypedValue::Integer(word) = value
    {
        return Some(ChosenQuality::ManaValueParity(
            word.get() - crate::state::CHOSEN_EVEN_WORD,
        ));
    }
    if let TypedValue::Color(color) = value {
        return Some(ChosenQuality::Color(chosen_color(*color)));
    }
    if let TypedValue::CreatureType(subtype) = value {
        return Some(ChosenQuality::CreatureType(*subtype));
    }
    if let TypedValue::BasicLandType(land) = value {
        return Some(ChosenQuality::BasicLandType(*land));
    }
    if let TypedValue::CardName(name) = value {
        return Some(ChosenQuality::CardName(*name));
    }
    if let TypedValue::CardType(card_type) = value {
        return RegionCardType::ALL
            .into_iter()
            .find(|kind| region_card_type_id(*kind) == Some(*card_type))
            .map(ChosenQuality::CardType);
    }
    None
}

pub fn object_number(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    number: vizier_rules::ObjectNumber,
) -> Option<i64> {
    use vizier_rules::ObjectNumber;
    match number {
        ObjectNumber::Power => queries.object_power(object),
        ObjectNumber::Toughness => queries.object_toughness(object),
        ObjectNumber::BasePower => queries
            .object_base_power_toughness(object)
            .map(|(power, _)| power),
        ObjectNumber::BaseToughness => queries
            .object_base_power_toughness(object)
            .map(|(_, toughness)| toughness),
        ObjectNumber::ManaValue => queries.object_mana_value(object),
        ObjectNumber::CommandZoneCasts => queries.object_command_casts(object),
        ObjectNumber::ToxicValue => queries.object_toxic_value(object),
        ObjectNumber::CastPositionThisTurn => {
            use vizier_rules::{HistoryMoveQuery, HistoryReduction, HistoryZone};
            // A position query can also name a resolved permanent. A target
            // here has to be the spell itself, never a later incarnation.
            if !matches!(object, ObjectReference::Live(_))
                || !queries.object_stack_fact(object, StackFact::Spell)?
            {
                return Some(0);
            }
            queries.moves_this_turn(
                HistoryMoveQuery {
                    reduction: HistoryReduction::Position,
                    ..HistoryMoveQuery::moves(None, Some(HistoryZone::Stack))
                },
                None,
                &[PredicateInput::Object(object)],
                &[],
            )
        }
        ObjectNumber::ControllerGraveyardCardCount => match object {
            ObjectReference::Live(_) => {
                queries.player_graveyard_card_count(queries.object_controller(object)?)
            }
            ObjectReference::LastKnown(_) => None,
        },
        ObjectNumber::PowerPlusToughness => queries
            .object_power(object)?
            .checked_add(queries.object_toughness(object)?),
        ObjectNumber::ColorCount => [1, 2, 4, 8, 16].into_iter().try_fold(0, |count, bit| {
            let color = ColorSet::from_bits(bit).ok()?;
            Some(count + i64::from(queries.object_has_any_colors(object, color)?))
        }),
    }
}

/// Zero is the result for an empty selection (CR 107.2), not a floor
/// on the greatest power or a ceiling on the least mana value.
pub(super) fn aggregate(
    queries: &dyn RuntimeQueries,
    objects: &[ObjectReference],
    measure: vizier_rules::ObjectMeasure,
    reduction: vizier_rules::ObjectReduction,
    maximum: u16,
) -> Result<RuntimeValue, EvaluationError> {
    use vizier_engine::query_aggregate::{self, Error, Reduction};
    use vizier_rules::{ObjectMeasure, ObjectReduction};
    if objects.is_empty() {
        return Ok(RuntimeValue::Int(0));
    }
    let bound = Some(usize::from(maximum));
    let oversized = |error: Error<EvaluationError>| match error {
        Error::CollectionBound => EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum,
        },
        Error::Overflow => EvaluationError::IntegerOverflow,
        Error::Query(error) => error,
    };
    if let ObjectMeasure::Quality(quality) = measure
        && reduction == ObjectReduction::LargestGroup
    {
        return largest_group(queries, objects, quality, maximum).map(RuntimeValue::Int);
    }
    if let ObjectMeasure::Quality(quality) = measure {
        // The verifier admits a distinct count or the largest group.
        return vizier_engine::query_distinct::count_all(objects, bound, |object| {
            queries
                .object_qualities(object, quality)
                .map(Some)
                .ok_or(EvaluationError::MissingPredicateQuery)
        })
        .map(RuntimeValue::Int)
        .map_err(oversized);
    }
    let read = |object: &ObjectReference| {
        match measure {
            ObjectMeasure::Number(number) => object_number(queries, object, number),
            // The runtime tag zero asks for the counters of every kind.
            ObjectMeasure::Counters(kind) => queries.object_reference_counter_count(
                object,
                kind.map_or(0, vizier_rules::CounterKind::runtime_tag),
            ),
            ObjectMeasure::Quality(_) => None,
        }
        .map(Some)
        .ok_or(EvaluationError::MissingPredicateQuery)
    };
    let reduce = |reduction| query_aggregate::integer(objects, bound, reduction, read);
    match reduction {
        ObjectReduction::Sum => reduce(Reduction::Sum),
        ObjectReduction::Maximum => reduce(Reduction::Maximum { floor: i64::MIN }),
        ObjectReduction::Minimum => reduce(Reduction::Minimum { ceiling: i64::MAX }),
        ObjectReduction::CountDistinct => {
            vizier_engine::query_distinct::count(objects, bound, read)
        }
        // The verifier admits a largest group only of a quality.
        ObjectReduction::LargestGroup => return Err(EvaluationError::MissingPredicateQuery),
    }
    .map(RuntimeValue::Int)
    .map_err(oversized)
}

/// The most objects of the selection that have one value of `quality` in
/// common. An object counts once for each of its values, and no value of any
/// object gives zero. One read of the qualities of each object.
fn largest_group(
    queries: &dyn RuntimeQueries,
    objects: &[ObjectReference],
    quality: vizier_rules::ObjectQuality,
    maximum: u16,
) -> Result<i64, EvaluationError> {
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum,
        });
    }
    let mut sizes = std::collections::BTreeMap::new();
    for object in objects {
        let values = queries
            .object_qualities(object, quality)
            .ok_or(EvaluationError::MissingPredicateQuery)?;
        for value in values
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
        {
            *sizes.entry(value).or_insert(0_i64) += 1;
        }
    }
    Ok(sizes.into_values().max().unwrap_or(0))
}

pub fn select(
    queries: &dyn RuntimeQueries,
    objects: Register,
    predicate: &ObjectPredicate,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let objects = object_set_value(registers, objects.index)?;
    if objects.len() > usize::from(maximum) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: objects.len(),
            maximum,
        });
    }
    let inputs = inputs
        .iter()
        .map(|register| input(registers, *register))
        .collect::<Result<Vec<_>, _>>()?;
    // Subtype inputs are literal operands, substituted before evaluation.
    let substitutions = queries.source_text_substitutions();
    let names = card_names(queries, predicate)?;
    // The values of each compared set are read once for all candidates.
    let shared = shared_values::of_sets(queries, predicate, &inputs)?;
    let members = set_members(queries, predicate, &inputs)?;
    let context = Context {
        queries,
        inputs: &inputs,
        substitutions: &substitutions,
        names: &names,
        members: &members,
        shared: &shared,
        negated: false,
    };
    let mut selected = Vec::new();
    for object in objects {
        if context.holds(object, predicate)? {
            selected.push(object.clone());
        }
    }
    Ok(RuntimeValue::ObjectSet(selected))
}

/// The value of one input register, by its declared type.
pub(super) fn input(
    registers: &RegisterFile,
    register: Register,
) -> Result<PredicateInput<'_>, EvaluationError> {
    match register.value_type {
        ValueType::Object => {
            super::object_value(registers, register.index).map(PredicateInput::Object)
        }
        ValueType::ObjectSet => {
            object_set_value(registers, register.index).map(PredicateInput::Objects)
        }
        ValueType::Player => player_value(registers, register.index).map(PredicateInput::Player),
        ValueType::Int => super::int_value(registers, register.index).map(PredicateInput::Int),
        ValueType::Subtype => {
            match super::require(registers, register.index, ValueType::Subtype)? {
                RuntimeValue::Subtype(name) => Ok(PredicateInput::SubtypeName(name)),
                RuntimeValue::CreatureType(id) => Ok(PredicateInput::Subtype(*id)),
                RuntimeValue::CreatureTypes(ids) => Ok(PredicateInput::Subtypes(ids)),
                _ => Err(EvaluationError::MissingPredicateQuery),
            }
        }
        ValueType::Color => match super::require(registers, register.index, ValueType::Color)? {
            RuntimeValue::Color(color) => Ok(PredicateInput::Color(chosen_color(*color))),
            _ => Err(EvaluationError::MissingPredicateQuery),
        },
        ValueType::CardName => {
            match super::require(registers, register.index, ValueType::CardName)? {
                RuntimeValue::CardName(name) => Ok(PredicateInput::CardName(*name)),
                _ => Err(EvaluationError::MissingPredicateQuery),
            }
        }
        _ => Err(EvaluationError::MissingPredicateQuery),
    }
}

/// The catalog identity of each name that the predicate states.
fn card_names(
    queries: &dyn RuntimeQueries,
    predicate: &ObjectPredicate,
) -> Result<CardNames, EvaluationError> {
    let mut names = CardNames::new();
    predicate.visit(&mut |atom| {
        if let ObjectPredicate::CardName(hash) = atom {
            names
                .entry(**hash)
                .or_insert_with(|| queries.resolve_card_name(**hash));
        }
    });
    if names.values().any(Option::is_none) {
        return Err(EvaluationError::MissingPredicateQuery);
    }
    Ok(names)
}

/// The members of each set that the predicate asks about, by input. Each set
/// is built once for all candidates.
fn set_members(
    queries: &dyn RuntimeQueries,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
) -> Result<SetMembers, EvaluationError> {
    let mut asked = std::collections::BTreeSet::new();
    predicate.visit(&mut |atom| {
        if let ObjectPredicate::InSet { input } | ObjectPredicate::AttachedToPlayer { input } = atom
        {
            asked.insert(*input);
        }
    });
    let mut members = SetMembers::new();
    for index in asked {
        let input = inputs.get(usize::from(index));
        let set = if let Some(PredicateInput::Objects(objects)) = input {
            objects.iter().cloned().collect()
        } else if let Some(PredicateInput::Player(player)) = input {
            queries
                .player_attachments(*player)
                .ok_or(EvaluationError::MissingPredicateQuery)?
                .into_iter()
                .collect()
        } else {
            return Err(EvaluationError::MissingPredicateQuery);
        };
        members.insert(index, set);
    }
    Ok(members)
}

/// Whether `object` satisfies `predicate`, whose input atoms read `inputs`.
/// A color atom reads its color words through the source's text
/// substitutions (rule 612.2).
pub fn holds(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
) -> Result<bool, EvaluationError> {
    Context {
        queries,
        inputs,
        substitutions,
        names: &card_names(queries, predicate)?,
        members: &set_members(queries, predicate, inputs)?,
        shared: &std::collections::BTreeMap::new(),
        negated: false,
    }
    .holds(object, predicate)
}

#[derive(Clone, Copy)]
struct Context<'a> {
    queries: &'a dyn RuntimeQueries,
    inputs: &'a [PredicateInput<'a>],
    names: &'a CardNames,
    members: &'a SetMembers,
    substitutions: &'a [TextWordSubstitution],
    /// The values of the compared sets of a selection. A single test reads a
    /// set when it reaches the atom.
    shared: &'a shared_values::OfSets,
    /// An odd number of negations encloses the node. An atom that reads a
    /// choice nobody made answers so that the whole predicate does not hold.
    negated: bool,
}

/// Whether `object` has any region card type set in `mask`.
fn has_card_types(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    mask: u8,
) -> Result<bool, EvaluationError> {
    // The runtime type mask has a fixed vocabulary. Reuse its stack storage
    // instead of allocating a list per candidate.
    let mut types = RegionCardType::ALL;
    let mut count = 0;
    for kind in RegionCardType::ALL {
        if mask & kind.runtime_bit() != 0 {
            types[count] = kind;
            count += 1;
        }
    }
    queries
        .object_has_any_region_card_type(object, &types[..count])
        .ok_or(EvaluationError::MissingPredicateQuery)
}

impl Context<'_> {
    fn matches_source_choice(
        &self,
        object: &ObjectReference,
        kind: EntryValueKind,
        source: u16,
    ) -> Result<bool, EvaluationError> {
        let choice = match self.input(source)? {
            PredicateInput::Object(source) => self.queries.chosen_quality(source, kind)?,
            PredicateInput::SourceCreatureType(subtype) if kind == EntryValueKind::CreatureType => {
                subtype.map(ChosenQuality::CreatureType)
            }
            PredicateInput::SourceCreatureType(_)
            | PredicateInput::Objects(_)
            | PredicateInput::Player(_)
            | PredicateInput::Subtype(_)
            | PredicateInput::Subtypes(_)
            | PredicateInput::SubtypeName(_)
            | PredicateInput::Int(_)
            | PredicateInput::Color(_)
            | PredicateInput::CardName(_) => return Err(EvaluationError::MissingPredicateQuery),
        };
        Ok(match choice {
            Some(quality) => self.has_quality(object, quality)?,
            None => self.negated,
        })
    }

    fn holds(
        &self,
        object: &ObjectReference,
        predicate: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let queries = self.queries;
        // An ability on the stack has none of the characteristics of a card
        // (rule 113.1), so no test of one holds for it.
        if reads_characteristics(predicate)
            && queries.object_stack_fact(object, StackFact::Ability) == Some(true)
        {
            return Ok(false);
        }
        Ok(match predicate {
            ObjectPredicate::All(members) => {
                for member in members {
                    if !self.holds(object, member)? {
                        return Ok(false);
                    }
                }
                true
            }
            ObjectPredicate::Any(members) => {
                for member in members {
                    if self.holds(object, member)? {
                        return Ok(true);
                    }
                }
                false
            }
            ObjectPredicate::Not(member) => !Context {
                negated: !self.negated,
                ..*self
            }
            .holds(object, member)?,
            ObjectPredicate::CountsAsNamed(name) => counts_as(queries, object, **name)?,
            ObjectPredicate::CardName(hash) => {
                let id = self
                    .names
                    .get(hash.as_ref())
                    .copied()
                    .flatten()
                    .ok_or_else(missing)?;
                queries
                    .object_has_card_name(object, id)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::CardTypes(mask) => has_card_types(queries, object, *mask)?,
            ObjectPredicate::Supertype(tag) => {
                let supertype = Supertype::from_runtime_tag(*tag).ok_or_else(missing)?;
                queries
                    .object_has_supertype(object, supertype)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::Subtype(input) => match self.input(*input)? {
                PredicateInput::Subtype(id) => queries.object_has_subtype_id(object, id),
                PredicateInput::Subtypes(ids) => queries.object_has_any_subtype_id(object, ids),
                PredicateInput::SubtypeName(name) => queries.object_has_subtype(object, name),
                PredicateInput::Player(_)
                | PredicateInput::Object(_)
                | PredicateInput::SourceCreatureType(_)
                | PredicateInput::Objects(_)
                | PredicateInput::Int(_)
                | PredicateInput::Color(_)
                | PredicateInput::CardName(_) => None,
            }
            .ok_or_else(missing)?,
            ObjectPredicate::Colors(mask) => {
                let mask = vizier_magic_state::primitives::color_bits(*mask, self.substitutions);
                let colors = ColorSet::from_bits(mask).map_err(|_| missing())?;
                queries
                    .object_has_any_colors(object, colors)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::Colorless => !queries
                .object_has_any_colors(
                    object,
                    ColorSet::from_bits(0b1_1111).map_err(|_| missing())?,
                )
                .ok_or_else(missing)?,
            ObjectPredicate::Keyword(tag) => queries
                .object_has_keyword(object, granted_keyword(*tag)?)
                .ok_or_else(missing)?,
            ObjectPredicate::KeywordFamily(family) => queries
                .object_has_keyword_family(object, *family)
                .ok_or_else(missing)?,
            ObjectPredicate::NonManaActivatedAbility => queries
                .object_has_nonmana_activated_ability(object)
                .ok_or_else(missing)?,
            // Each of the five reads is constant for one object.
            ObjectPredicate::HasBasicLandType => {
                let mut found = false;
                for land in [
                    BasicLandType::Plains,
                    BasicLandType::Island,
                    BasicLandType::Swamp,
                    BasicLandType::Mountain,
                    BasicLandType::Forest,
                ] {
                    found = found
                        || queries
                            .object_has_basic_land_type(object, land)
                            .ok_or_else(missing)?;
                }
                found
            }
            ObjectPredicate::AttackingPlayer { defender, input } => queries
                .object_attacks_player(object, *defender, self.player(*input)?)
                .ok_or_else(missing)?,
            ObjectPredicate::BlockRelation { role, input } => {
                let PredicateInput::Object(other) = self.input(*input)? else {
                    return Err(missing());
                };
                let (blocker, attacker) = match role {
                    vizier_rules::BlockRole::Blocker => (object, other),
                    vizier_rules::BlockRole::Blocked => (other, object),
                };
                queries
                    .object_blocks(blocker, attacker)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::InSet { input } | ObjectPredicate::AttachedToPlayer { input } => self
                .members
                .get(input)
                .ok_or_else(missing)?
                .contains(object),
            ObjectPredicate::InBlockWith { role, member } => {
                let partners = queries
                    .object_block_partners(object, *role)
                    .ok_or_else(missing)?;
                let mut found = false;
                for partner in &partners {
                    if self.holds(partner, member)? {
                        found = true;
                        break;
                    }
                }
                found
            }
            ObjectPredicate::ActedWith { act, role, partner } => {
                self.acted_with(object, (*act, *role), partner)?
            }
            ObjectPredicate::PairedWith(member) => {
                match queries.object_paired_partner(object).ok_or_else(missing)? {
                    Some(partner) => self.holds(&partner, member)?,
                    None => false,
                }
            }
            ObjectPredicate::HasAttached(test) => {
                let attached = queries.object_attachments(object).ok_or_else(missing)?;
                let mut found = false;
                for attachment in &attached {
                    if self.holds(attachment, test)? {
                        found = true;
                        break;
                    }
                }
                found
            }
            ObjectPredicate::ManaSpentFrom { activation, source } => {
                self.mana_spent_from(object, *activation, source)?
            }
            ObjectPredicate::TargetsPermanent(test) => {
                let targets = queries.object_stack_targets(object).ok_or_else(missing)?;
                let related = Context {
                    queries: queries.related_queries().unwrap_or(queries),
                    ..*self
                };
                let mut found = false;
                for target in &targets.permanents {
                    if related.holds(target, test)? {
                        found = true;
                        break;
                    }
                }
                found
            }
            ObjectPredicate::TargetsPlayer(players) => self.targets_player(object, *players)?,
            ObjectPredicate::OnStack(fact) => queries
                .object_stack_fact(object, *fact)
                .ok_or_else(missing)?,
            ObjectPredicate::AbilityOf(source) => {
                match queries.object_ability_source(object).ok_or_else(missing)? {
                    None => false,
                    Some(reference) => {
                        let related = Context {
                            queries: queries.related_queries().unwrap_or(queries),
                            ..*self
                        };
                        related.holds(&reference, source)?
                    }
                }
            }
            ObjectPredicate::CastFrom { zone, owner, by } => {
                self.cast_from(object, (*zone, owner, by.as_ref()))?
            }
            ObjectPredicate::ControlledBy(input) => {
                queries.object_controller(object).ok_or_else(missing)? == self.player(*input)?
            }
            ObjectPredicate::ControlledByMonarch => monarch_controls(queries, object)?,
            ObjectPredicate::ControlledByOpponentOf(input) => {
                let controller = queries.object_controller(object).ok_or_else(missing)?;
                queries
                    .players_are_opponents(self.player(*input)?, controller)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::OwnedBy(input) => {
                queries.object_owner(object).ok_or_else(missing)? == self.player(*input)?
            }
            ObjectPredicate::OwnedByOpponentOf(input) => {
                let owner = queries.object_owner(object).ok_or_else(missing)?;
                queries
                    .players_are_opponents(self.player(*input)?, owner)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::SameObject(input) => {
                let PredicateInput::Object(other) = self.input(*input)? else {
                    return Err(missing());
                };
                queries.same_object(object, other)
            }
            ObjectPredicate::SharesWithExiled { quality, input } => {
                self.shares_with_exiled(object, *quality, *input)?
            }
            ObjectPredicate::SharesWithPresent {
                quality,
                with,
                set,
                member,
            } => self.shares_with_present(object, (*quality, *with), *set, member)?,
            ObjectPredicate::ExtremeAmongPresent {
                number,
                highest,
                member,
            } => self.extreme_among_present(object, (*number, *highest), member)?,
            ObjectPredicate::Shares {
                quality,
                with,
                input,
            } => shared_values::holds(
                queries,
                object,
                (*quality, *with),
                self.input(*input)?,
                self.shared.get(&(*quality, *with, *input)),
            )?,
            ObjectPredicate::Compare {
                number,
                comparison,
                value,
            } => {
                let actual = object_number(queries, object, *number).ok_or_else(missing)?;
                comparison.holds(actual, *value)
            }
            ObjectPredicate::CompareInput {
                number,
                comparison,
                input,
            } => {
                let PredicateInput::Int(bound) = self.input(*input)? else {
                    return Err(missing());
                };
                self.has_number(object, *number)?
                    && comparison.holds(
                        object_number(queries, object, *number).ok_or_else(missing)?,
                        bound,
                    )
            }
            ObjectPredicate::ParityInput { number, input } => {
                let PredicateInput::Int(parity) = self.input(*input)? else {
                    return Err(missing());
                };
                self.has_number(object, *number)?
                    && object_number(queries, object, *number)
                        .ok_or_else(missing)?
                        .rem_euclid(2)
                        == parity
            }
            ObjectPredicate::Modified => queries.object_is_modified(object).ok_or_else(missing)?,
            ObjectPredicate::HasCounter => queries
                .object_reference_has_counter(object)
                .ok_or_else(missing)?,
            ObjectPredicate::CounterCount {
                kind,
                comparison,
                value,
            } => {
                // The tag zero asks for the counters of every kind.
                let tag = kind.map_or(0, vizier_rules::CounterKind::runtime_tag);
                let actual = queries
                    .object_reference_counter_count(object, tag)
                    .ok_or_else(missing)?;
                comparison.holds(actual, *value)
            }
            ObjectPredicate::Token => queries.object_is_token(object).ok_or_else(missing)?,
            ObjectPredicate::Tapped => queries.object_is_tapped(object).ok_or_else(missing)?,
            ObjectPredicate::Attacking => {
                queries.object_is_attacking(object).ok_or_else(missing)?
            }
            ObjectPredicate::Blocking => queries.object_is_blocking(object).ok_or_else(missing)?,
            ObjectPredicate::State(fact) => queries
                .object_has_state(object, *fact)
                .ok_or_else(missing)?,
            ObjectPredicate::DamagedThisTurnBy(input) => {
                let source = self.object(*input)?;
                queries
                    .object_was_damaged_by(object, source)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::ConvokedSource(input) => {
                let source = self.object(*input)?;
                queries
                    .object_convoked(object, source)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::CountersPut { by, kind } => self.counters_put(object, *by, *kind)?,
            ObjectPredicate::DamagedPlayerThisTurn(input) => {
                let player = self.player(*input)?;
                queries
                    .object_damaged_player(object, player)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::ChosenBySource { kind, source } => {
                self.matches_source_choice(object, *kind, *source)?
            }
            ObjectPredicate::CardProperty(property) => queries
                .object_has_card_property(object, *property)
                .ok_or_else(missing)?,
            ObjectPredicate::HasCardNameInput(input) => {
                let PredicateInput::CardName(name) = self.input(*input)? else {
                    return Err(missing());
                };
                self.has_quality(object, ChosenQuality::CardName(name))?
            }
            ObjectPredicate::HasColorInput(input) => {
                let PredicateInput::Color(color) = self.input(*input)? else {
                    return Err(missing());
                };
                self.has_quality(object, ChosenQuality::Color(color))?
            }
            ObjectPredicate::HasCardTypeInput(input) => {
                let PredicateInput::Int(tag) = self.input(*input)? else {
                    return Err(missing());
                };
                let Some(kind) = vizier_content_magic::DeckCardType::from_runtime_tag(tag) else {
                    return Err(missing());
                };
                queries
                    .object_has_deck_card_type(object, kind)
                    .ok_or_else(missing)?
            }
            ObjectPredicate::AttachedTo(host) => self.attached_to(object, host)?,
        })
    }

    /// Whether the object is attached to a permanent that the host test
    /// accepts. "Attached to this creature", after it left, names what was
    /// attached as it last was (rule 608.2h).
    fn attached_to(
        &self,
        object: &ObjectReference,
        host: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let queries = self.queries;
        if let ObjectPredicate::SameObject(input) = host
            && let PredicateInput::Object(named) = self.input(*input)?
            && let Some(answer) = queries.attached_to_departed(object, named)
        {
            return Ok(answer);
        }
        Ok(match queries.attached_object(object) {
            RuntimeLookup::Present(attached) => self.holds(&attached, host)?,
            RuntimeLookup::Absent => false,
            RuntimeLookup::Unavailable => return Err(missing()),
        })
    }

    /// Whether a target of the object is one of these players.
    fn targets_player(
        &self,
        object: &ObjectReference,
        players: TargetedPlayers,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let queries = self.queries;
        let targets = queries.object_stack_targets(object).ok_or_else(missing)?;
        Ok(match players {
            TargetedPlayers::Any => !targets.players.is_empty(),
            TargetedPlayers::Player(input) => targets.players.contains(&self.player(input)?),
            TargetedPlayers::OpponentOf(input) => {
                let player = self.player(input)?;
                let related = queries.related_queries().unwrap_or(queries);
                let mut found = false;
                for target in &targets.players {
                    if related
                        .players_are_opponents(player, *target)
                        .ok_or_else(missing)?
                    {
                        found = true;
                        break;
                    }
                }
                found
            }
        })
    }

    /// Whether the object was cast from the zone, of the owner, by the player.
    fn cast_from(
        &self,
        object: &ObjectReference,
        (zone, owner, by): (CastZone, &CastZoneOwner, Option<&u16>),
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        Ok(
            match self
                .queries
                .object_cast_origin(object)
                .ok_or_else(missing)?
            {
                None => false,
                Some(cast) => {
                    let zone_holds = zone == CastZone::Any || cast.zone == zone;
                    let owner_holds = match owner {
                        CastZoneOwner::Any => true,
                        CastZoneOwner::Caster => cast.owner == Some(cast.caster),
                        CastZoneOwner::Player(input) => cast.owner == Some(self.player(*input)?),
                    };
                    let by_holds = match by {
                        None => true,
                        Some(input) => cast.caster == self.player(*input)?,
                    };
                    zone_holds && owner_holds && by_holds
                }
            },
        )
    }

    fn has_quality(
        &self,
        object: &ObjectReference,
        quality: ChosenQuality,
    ) -> Result<bool, EvaluationError> {
        let queries = self.queries;
        match quality {
            ChosenQuality::Color(color) => {
                let mut colors = ColorSet::default();
                colors.insert(color);
                queries.object_has_any_colors(object, colors)
            }
            ChosenQuality::CreatureType(subtype) => queries.object_has_subtype_id(object, subtype),
            ChosenQuality::BasicLandType(land) => queries.object_has_basic_land_type(object, land),
            ChosenQuality::CardType(card_type) => {
                queries.object_has_any_region_card_type(object, &[card_type])
            }
            // Rule 201.2: the object has this name among its names.
            ChosenQuality::CardName(name) => queries.object_has_card_name(object, name),
            ChosenQuality::ManaValueParity(remainder) => queries
                .object_mana_value(object)
                .map(|value| value.rem_euclid(2) == remainder),
        }
        .ok_or(EvaluationError::MissingPredicateQuery)
    }

    /// Only a creature has power and toughness (rule 208.3). The query
    /// answers zero for another permanent, which no comparison may read.
    fn has_number(
        &self,
        object: &ObjectReference,
        number: vizier_rules::ObjectNumber,
    ) -> Result<bool, EvaluationError> {
        use vizier_rules::ObjectNumber;
        match number {
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness
            | ObjectNumber::BasePower
            | ObjectNumber::BaseToughness => self
                .queries
                .object_has_any_region_card_type(
                    object,
                    &[RegionCardType::Permanent(PermanentType::Creature)],
                )
                .ok_or(EvaluationError::MissingPredicateQuery),
            ObjectNumber::ManaValue
            | ObjectNumber::ColorCount
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::ToxicValue
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => Ok(true),
        }
    }

    /// Whether mana from a source that the member matches was spent.
    fn mana_spent_from(
        &self,
        object: &ObjectReference,
        activation: bool,
        source: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        let sources = if activation {
            self.queries.activation_mana_sources()
        } else {
            self.queries.mana_sources(object)
        }
        .ok_or(EvaluationError::MissingPredicateQuery)?;
        for paid in &sources {
            if self.holds(paid, source)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether counters were put on the object this turn, by the player in
    /// the input if one is named.
    fn counters_put(
        &self,
        object: &ObjectReference,
        by: Option<u16>,
        kind: Option<vizier_content_magic::CounterKind>,
    ) -> Result<bool, EvaluationError> {
        let by = by.map(|input| self.player(input)).transpose()?;
        self.queries
            .object_counters_put(object, by, kind)
            .ok_or(EvaluationError::MissingPredicateQuery)
    }

    fn acted_with(
        &self,
        object: &ObjectReference,
        side: (vizier_rules::PairAct, vizier_rules::PairRole),
        partner: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        self.queries
            .object_acted_with(object, side, self.inputs, &mut |recorded, other| {
                Context {
                    queries: recorded,
                    ..*self
                }
                .holds(other, partner)
            })
            .ok_or(EvaluationError::MissingPredicateQuery)?
    }

    fn shares_with_exiled(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
        source: u16,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let PredicateInput::Object(source) = self.input(source)? else {
            return Err(missing());
        };
        let exiled = self
            .queries
            .exiled_shared_values(quality, source)
            .ok_or_else(missing)?;
        let shared = self
            .queries
            .object_shared_values(object, quality)
            .ok_or_else(missing)?;
        Ok(shared.iter().any(|value| exiled.contains(value)))
    }

    fn input(&self, input: u16) -> Result<PredicateInput<'_>, EvaluationError> {
        self.inputs
            .get(usize::from(input))
            .copied()
            .ok_or(EvaluationError::MissingPredicateQuery)
    }

    fn object(&self, input: u16) -> Result<&ObjectReference, EvaluationError> {
        match self.input(input)? {
            PredicateInput::Object(object) => Ok(object),
            PredicateInput::Player(_)
            | PredicateInput::SourceCreatureType(_)
            | PredicateInput::Objects(_)
            | PredicateInput::Subtype(_)
            | PredicateInput::SubtypeName(_)
            | PredicateInput::Subtypes(_)
            | PredicateInput::Int(_)
            | PredicateInput::Color(_)
            | PredicateInput::CardName(_) => Err(EvaluationError::MissingPredicateQuery),
        }
    }

    fn player(&self, input: u16) -> Result<PlayerId, EvaluationError> {
        match self.input(input)? {
            PredicateInput::Player(player) => Ok(player),
            PredicateInput::Object(_)
            | PredicateInput::SourceCreatureType(_)
            | PredicateInput::Objects(_)
            | PredicateInput::Subtype(_)
            | PredicateInput::SubtypeName(_)
            | PredicateInput::Subtypes(_)
            | PredicateInput::Int(_)
            | PredicateInput::Color(_)
            | PredicateInput::CardName(_) => Err(EvaluationError::MissingPredicateQuery),
        }
    }
}

#[test]
fn aggregate_objects_enforces_bounds_before_reading_any_characteristics() {
    use crate::test_queries::{FixedStateQueries, NoQueries};
    use vizier_core::ObjectId;
    use vizier_rules::{ObjectMeasure, ObjectNumber, ObjectReduction};

    let objects = [
        ObjectReference::Live(ObjectId::from_parts(31, 1)),
        ObjectReference::Live(ObjectId::from_parts(32, 1)),
    ];
    for (measure, reduction, expected) in [
        (
            ObjectMeasure::Number(ObjectNumber::Toughness),
            ObjectReduction::Sum,
            10,
        ),
        (
            ObjectMeasure::Number(ObjectNumber::ManaValue),
            ObjectReduction::Minimum,
            4,
        ),
        (
            ObjectMeasure::Number(ObjectNumber::ManaValue),
            ObjectReduction::Maximum,
            4,
        ),
        (
            ObjectMeasure::Number(ObjectNumber::ManaValue),
            ObjectReduction::CountDistinct,
            1,
        ),
    ] {
        assert_eq!(
            aggregate(&FixedStateQueries, &objects, measure, reduction, 2),
            Ok(RuntimeValue::Int(expected))
        );
        assert_eq!(
            aggregate(&NoQueries, &[], measure, reduction, 2),
            Ok(RuntimeValue::Int(0))
        );
        assert_eq!(
            aggregate(&NoQueries, &objects, measure, reduction, 1),
            Err(EvaluationError::SelectionBoundExceeded {
                actual: 2,
                maximum: 1
            })
        );
        assert_eq!(
            aggregate(&NoQueries, &objects, measure, reduction, 2),
            Err(EvaluationError::MissingPredicateQuery)
        );
    }
}

/// Whether the controller of the object is the monarch.
fn monarch_controls(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
) -> Result<bool, EvaluationError> {
    let controller = queries
        .object_controller(object)
        .ok_or(EvaluationError::MissingPredicateQuery)?;
    let monarch = queries
        .player_fact(controller, vizier_rules::PlayerFact::Monarch)
        .ok_or(EvaluationError::MissingPredicateQuery)?;
    Ok(monarch != 0)
}

fn counts_as(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    name: vizier_core::Hash256,
) -> Result<bool, EvaluationError> {
    queries
        .object_counts_as_named(object, name)
        .ok_or(EvaluationError::MissingPredicateQuery)
}

/// The atoms that read a characteristic of a card or a permanent.
fn reads_characteristics(predicate: &ObjectPredicate) -> bool {
    matches!(
        predicate,
        ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::Compare { .. }
            | ObjectPredicate::CompareInput { .. }
            | ObjectPredicate::ParityInput { .. }
    )
}

#[test]
fn controller_counts_follow_the_candidate_controller_and_fail_closed() {
    use crate::test_queries::{FixedStateQueries, NoQueries};
    use vizier_core::ObjectId;
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

    // In this fixture the owners are opposite to the current controllers.
    let first = ObjectReference::Live(ObjectId::from_parts(31, 1));
    let second = ObjectReference::Live(ObjectId::from_parts(32, 1));
    let unknown = ObjectReference::Live(ObjectId::from_parts(33, 1));
    let missing_count = ObjectReference::Live(ObjectId::from_parts(34, 1));
    let graveyard = ObjectPredicate::Compare {
        number: ObjectNumber::ControllerGraveyardCardCount,
        comparison: IntegerComparison::GreaterThanOrEqual,
        value: 8,
    };
    for (object, expected) in [(&first, false), (&second, true)] {
        assert_eq!(
            holds(&NoQueries, object, &graveyard, &[], &[]),
            Ok(expected)
        );
    }
    {
        let predicate = &graveyard;
        assert_eq!(
            holds(&NoQueries, &unknown, predicate, &[], &[]),
            Err(EvaluationError::MissingPredicateQuery)
        );
        assert_eq!(
            holds(&NoQueries, &missing_count, predicate, &[], &[]),
            Err(EvaluationError::MissingPredicateQuery)
        );
        assert_eq!(
            holds(&FixedStateQueries, &first, predicate, &[], &[]),
            Err(EvaluationError::MissingPredicateQuery)
        );
        let negated = ObjectPredicate::Not(Box::new((*predicate).clone()));
        assert_eq!(
            holds(&NoQueries, &unknown, &negated, &[], &[]),
            Err(EvaluationError::MissingPredicateQuery)
        );
    }
}
