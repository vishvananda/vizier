//! Owner of `ir::ObjectFilter`: the engine's object predicate tree.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::ColorSet;
use vizier_rules::{
    BlockRole, Capability, MAXIMUM_BOUNDED_ITEMS, MAXIMUM_PREDICATE_DEPTH, MAXIMUM_PREDICATE_NODES,
    ObjectPredicate, ObjectQuality, ObjectRelationKind, ObjectStateFact, Operation, PairAct,
    PairRole, Register, SelectorKind, SharedQuality, SharedWith, ValueType,
};

#[path = "filter_attached_damage.rs"]
mod attached_damage;
#[path = "filter_attacks.rs"]
mod attacks;
#[path = "filter_gaps.rs"]
mod gaps;
#[path = "filter_history.rs"]
mod history;
pub(super) use history::became_blocked;
#[path = "filter_keywords.rs"]
mod keywords;
#[path = "filter_mana_source.rs"]
pub(super) mod mana_source;
#[path = "filter_present.rs"]
mod present;
#[path = "filter_sets.rs"]
mod sets;
#[path = "filter_shares.rs"]
mod shares;
#[path = "filter_stack.rs"]
mod stack;
pub(super) use stack::{reads_adventure, spell_quality};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter_number::{self, Bound};
use super::{filter_state, players, vocabulary};

/// Tokens whose creation event was caused by this source (rule 607.2a).
pub(super) fn tokens_created_with_source(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::Token))
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CreatedWith(ir::ObjectRef::Source)))
}

/// Live creature domain controlled by the current active player.
pub(super) fn active_player_creatures(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Active))
            )
        })
}

/// Each predicate operand required by the registered-turn destruction query.
pub(super) fn registered_turn_nonattackers(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 5
        && parts.iter().any(|p| matches!(p, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|p| matches!(p, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Subtype(SubType::Wall))))
        && parts.iter().any(|p| matches!(p, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)) if players::active_at_registration(player)))
        && parts.iter().any(|p| matches!(p, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::History { event: ir::ObjectHistory::Attacked, window: ir::ObjectWindow::TurnOf(moment) } if matches!(moment.as_ref(), ir::Moment::DelayedRegistration))))
        && parts.iter().any(|p| matches!(p, ir::ObjectFilter::ControlledContinuouslySince { player, since: ir::Moment::StartOfTurnContaining(moment) } if players::active_at_registration(player) && matches!(moment.as_ref(), ir::Moment::DelayedRegistration)))
}

/// The exception understood by the deployed draw-step restriction.
pub(super) fn flying_or_islandwalking_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
    let F::AllOf(parts) = filter else {
        return false;
    };
    if parts.len() != 2
        || !parts
            .iter()
            .any(|part| matches!(part, F::CardType(CardType::Creature)))
    {
        return false;
    }
    parts.iter().any(|part| {
        let F::AnyOf(exceptions) = part else { return false };
        exceptions.len() == 2
            && exceptions.iter().any(|part| matches!(part, F::HasKeyword(ir::Keyword::Flying)))
            && exceptions.iter().any(|part| matches!(part,
                F::HasKeyword(ir::Keyword::Landwalk(land)) if matches!(land.as_ref(), F::Subtype(SubType::Island))))
    })
}

/// The complete predicate for creatures with flying in the combat slot.
pub(super) fn flying_creatures(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    if let ir::ObjectFilter::AllOf(parts) = filter {
        matches!(
            parts.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::HasKeyword(ir::Keyword::Flying)
            ] | [
                ir::ObjectFilter::HasKeyword(ir::Keyword::Flying),
                ir::ObjectFilter::CardType(CardType::Creature)
            ]
        )
    } else {
        false
    }
}

/// Damage restriction operands retain the complete conjunction or union.
pub(super) fn controlled_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let F::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|p| matches!(p, F::CardType(CardType::Creature)))
        && parts.iter().any(|p| {
            matches!(
                p,
                F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        })
}

pub(super) fn source_and_banded_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let F::AnyOf(parts) = filter else {
        return false;
    };
    if parts.len() != 2
        || !parts
            .iter()
            .any(|p| matches!(p, F::SameObject(ir::ObjectRef::Source)))
    {
        return false;
    }
    parts.iter().any(|p| {
        let F::AllOf(items) = p else {
            return false;
        };
        items.len() == 2
            && items
                .iter()
                .any(|p| matches!(p, F::CardType(CardType::Creature)))
            && items
                .iter()
                .any(|p| matches!(p, F::BandedWith(ir::ObjectRef::Source)))
    })
}

pub(super) fn unblocked_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let F::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|p| matches!(p, F::CardType(CardType::Creature)))
        && parts
            .iter()
            .any(|p| matches!(p, F::State(ir::ObjectState::Unblocked)))
}

pub(super) fn controlled_odd_mana_value(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    let F::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts.iter().any(|p| {
            matches!(
                p,
                F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        })
        && parts.iter().any(|p| {
            matches!(
                p,
                F::Property {
                    property: ir::Property::ManaValue,
                    test: ir::NumberTest::Compare {
                        comparison: ir::Comparison::SameParity,
                        value: ir::Expr::Constant(1)
                    }
                }
            )
        })
}

/// The static combat slot can represent a creature whose current power is
/// strictly below the source's current power. No other predicate is erased.
pub(super) fn creature_power_below_source(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    if parts.len() != 2 {
        return false;
    }
    let creature =
        |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::CardType(CardType::Creature));
    let below = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::Property {
                property: ir::Property::Power,
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::Less,
                    value: ir::Expr::ObjectProperty {
                        object: ir::ObjectRef::Source,
                        property: ir::Property::Power,
                        information: ir::Information::CurrentOrLastKnown,
                    },
                },
            }
        )
    };
    (creature(&parts[0]) && below(&parts[1])) || (below(&parts[0]) && creature(&parts[1]))
}

/// A cast-history counter is available only for these exact predicates.
pub(super) fn cast_qualifier(
    filter: &ir::ObjectFilter,
) -> Option<vizier_content_magic::SpellCastQualifier> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter as F, ObjectState, Property};
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::SpellCastQualifier as Q;
    if matches!(filter, F::State(ObjectState::HasX)) {
        return Some(Q::ManaCostContainsX);
    }
    if matches!(filter, F::CardType(CardType::Enchantment)) {
        return Some(Q::Enchantment);
    }
    if matches!(filter, F::CardType(CardType::Instant)) {
        return Some(Q::Instant);
    }
    if let F::Not(inner) = filter
        && matches!(inner.as_ref(), F::CardType(CardType::Creature))
    {
        return Some(Q::Noncreature);
    }
    if let F::AnyOf(types) = filter
        && matches!(
            types.as_slice(),
            [
                F::CardType(CardType::Instant),
                F::CardType(CardType::Sorcery)
            ] | [
                F::CardType(CardType::Sorcery),
                F::CardType(CardType::Instant)
            ]
        )
    {
        return Some(Q::InstantOrSorcery);
    }
    if matches!(
        filter,
        F::Property {
            property: Property::ColorCount,
            test: NumberTest::Compare {
                comparison: Comparison::Greater,
                value: Expr::Constant(1)
            }
        }
    ) {
        return Some(Q::Multicolored);
    }
    None
}

/// Landwalk's restriction accepts a land quality or a single land subtype,
/// optionally qualified by snow. No other predicate may be discarded.
pub(super) fn landwalk_restriction(
    filter: &ir::ObjectFilter,
) -> Option<(vizier_rules::RestrictionKind, Option<&'static str>)> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Not, Subtype, Supertype};
    use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};
    use vizier_rules::RestrictionKind;
    let mut parts = Vec::new();
    if let AllOf(items) = filter {
        parts.extend(items.iter());
    } else {
        parts.push(filter);
    }
    if parts.len() > 1
        && let Some(index) = parts
            .iter()
            .position(|part| matches!(part, Type(CardType::Land)))
    {
        parts.remove(index);
    }
    if let [Supertype(SuperType::Legendary)] = parts.as_slice() {
        return Some((RestrictionKind::LegendaryLandwalk, None));
    }
    if let [Supertype(SuperType::Snow)] = parts.as_slice() {
        return Some((RestrictionKind::SnowLandwalk, None));
    }
    if let [Not(inner)] = parts.as_slice()
        && matches!(inner.as_ref(), Supertype(SuperType::Basic))
    {
        return Some((RestrictionKind::NonbasicLandwalk, None));
    }
    if let [Subtype(kind)] = parts.as_slice() {
        return Some((
            RestrictionKind::LandwalkSubtype,
            Some(vocabulary::land_subtype_name(kind)?),
        ));
    }
    if let [Supertype(SuperType::Snow), Subtype(kind)]
    | [Subtype(kind), Supertype(SuperType::Snow)] = parts.as_slice()
    {
        return Some((
            RestrictionKind::SnowLandwalkSubtype,
            Some(vocabulary::land_subtype_name(kind)?),
        ));
    }
    None
}

/// A lowered filter: the predicate an object satisfies, or none when every
/// object of the domain matches, and the values its input atoms read.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Filter {
    pub predicate: Option<ObjectPredicate>,
    pub inputs: Vec<Input>,
    /// The zone the objects must be in, when the filter names one and the
    /// caller reads it.
    pub zone: Option<CardZone>,
}

/// A zone a filter confines its cards to. Each player has a graveyard (rule
/// 404.1), and all players share exile (rule 406.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardZone {
    /// "In your graveyard": the ability controller's.
    YourGraveyard,
    /// "In a graveyard": any player's.
    AnyGraveyard,
    /// "In exile", as in "each card exiled this way".
    Exile,
}

/// What a caller of a filter can read beyond its predicate.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts about the caller"
)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Reads {
    /// The graveyard the objects are in.
    pub zone: bool,
    /// Whether the objects are in exile.
    pub exile: bool,
    /// The caller can supply the source object.
    pub source: bool,
    /// The candidates are on the battlefield as they are read, so what is
    /// attached to them can be asked.
    pub attached: bool,
    /// A region selection binds semantic name identities before its scan.
    pub names: bool,
    /// A card in a graveyard can also have an instant or sorcery subtype.
    pub card_subtypes: bool,
    /// The candidates are live battlefield permanents.
    pub live_permanents: bool,
    /// The caller performs the predicate in the program that its scope
    /// emits, so a comparison bound that the program computes can be an
    /// input.
    pub computed: bool,
    /// The candidates are graveyard cards, and the program selects them. The
    /// selection can then ask how each one arrived this turn.
    pub arrivals: bool,
    /// The candidates are spells on the stack or being cast, so the filter
    /// can ask what they target and where they were cast from.
    pub stack: bool,
    /// The candidates are on the stack as the filter is read, so it can ask
    /// what kind of stack object each one is.
    pub on_stack: bool,
    /// The candidates are spells and permanents together, so a zone of the
    /// filter can tell them apart.
    pub spell_or_permanent: bool,
    /// The caller admits only spells that the ability's controller casts.
    pub caster_is_controller: bool,
    /// The candidates are the targets of an ability, so a comparison bound
    /// can be a value that the engine reads at the choice.
    pub target: bool,
    /// The caller emits a program whose numbers of the source and of its
    /// host the engine reads again each time it tests a candidate.
    pub rule_numbers: bool,
    /// The caller is a static rule whose reader runs after every layer, so a
    /// comparison bound can be a read-only program of the source and its
    /// controller.
    pub rule_bounds: bool,
}

/// A value an input atom reads. The ability's controller and subtype
/// constants stay symbolic, so a target can read them from its frame; the
/// body materializes them as registers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Source,
    Controller,
    Register(Register),
    Subtype(String),
    /// The X that the ability announces, which only a target reads.
    ChosenX,
    /// A read-only program that only a target reads.
    Counted(Box<vizier_content_magic::StaticContributionValue<vizier_rules::Program>>),
    /// The player of the event, which only a target reads: the trigger
    /// stores that player and the engine reads it at each check.
    EventPlayer,
    /// The defending player of the source's attack, which only a target
    /// reads.
    DefendingPlayer,
    /// The player whose turn it is, which only a target reads.
    ActivePlayer,
    /// A number of the object of the event, which only a target reads.
    EventObject(vizier_rules::ObjectNumber),
    /// The number that a reflexive ability captured, which only a target
    /// reads.
    EventAmount,
    /// The card that the departed source became, which only a target reads
    /// (rule 400.7).
    SourceSuccessor,
    /// The card that the object of the event became (rule 400.7).
    EventSuccessor,
}

/// The registers of a filter's inputs, emitting a constant for each subtype.
pub fn registers(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: Vec<Input>,
) -> Lowered<Vec<Register>> {
    inputs
        .into_iter()
        .map(|input| {
            Ok(match input {
                Input::Source => scope
                    .source_object()
                    .or_else(|| scope.bindings.source_characteristics(&mut scope.emitter))
                    .ok_or_else(|| {
                        lowering.refuse(
                            "ObjectRef",
                            &ir::ObjectRef::Source,
                            NodeCapability::Engine("the source as an object in this frame"),
                        )
                    })?,
                Input::Controller => scope.controller(),
                Input::Register(register) => register,
                Input::Subtype(value) => {
                    let register = scope.emitter.register(ValueType::Subtype);
                    scope.emitter.push(Operation::ConstSubtype {
                        out: register,
                        value,
                    });
                    register
                }
                // Only a target reads these, and it emits no registers.
                Input::ChosenX => {
                    return Err(lowering.refuse(
                        "Expr",
                        &ir::Expr::AnnouncedX,
                        NodeCapability::Engine("an X that this program does not hold"),
                    ));
                }
                Input::SourceSuccessor => {
                    return Err(lowering.refuse(
                        "ObjectRef",
                        &ir::ObjectRef::EventDestination,
                        NodeCapability::Binding("card that the source became"),
                    ));
                }
                Input::EventSuccessor => {
                    return Err(lowering.refuse(
                        "ObjectRef",
                        &ir::ObjectRef::EventDestination,
                        NodeCapability::Binding("card that the event object became"),
                    ));
                }
                Input::EventPlayer => {
                    return Err(lowering.refuse(
                        "PlayerRef",
                        &ir::PlayerRef::EventSubject,
                        NodeCapability::Binding("event player"),
                    ));
                }
                Input::EventObject(_) | Input::EventAmount => {
                    return Err(lowering.refuse(
                        "ObjectRef",
                        &ir::ObjectRef::EventSubject,
                        NodeCapability::Binding("target bound"),
                    ));
                }
                Input::DefendingPlayer | Input::ActivePlayer => {
                    return Err(lowering.refuse(
                        "PlayerRef",
                        &ir::PlayerRef::Active,
                        NodeCapability::Binding("player of the combat or the turn"),
                    ));
                }
                Input::Counted(_) => {
                    return Err(lowering.refuse(
                        "ObjectRef",
                        &ir::ObjectRef::Source,
                        NodeCapability::Binding("target bound"),
                    ));
                }
            })
        })
        .gather()
}

pub fn lower_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    lower_reading(lowering, scope, Reads::default(), filter)
}

/// The filter of a selection or a condition that the scope's program
/// performs.
pub(super) fn lower_performed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    // The program binds its source, or refuses when its frame has none.
    let reads = Reads {
        computed: true,
        source: true,
        names: true,
        ..Reads::default()
    };
    lower_reading(lowering, scope, reads, filter)
}

/// The filter of a condition on the card that is about to enter, which still
/// has the record of its cast (rule 400.7d).
pub(super) fn lower_entering(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    let reads = Reads {
        computed: true,
        source: true,
        stack: true,
        ..Reads::default()
    };
    lower_reading(lowering, scope, reads, filter)
}

/// Project an entry predicate onto the restriction contract understood by
/// the battlefield entry query. No other predicate or input can be dropped.
pub(super) fn entry_restriction(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<(Option<u8>, bool)> {
    let mut scope = Scope::default();
    let lowered = lower_filter(lowering, &mut scope, filter)?;
    let controller =
        |index: u16| lowered.inputs.get(usize::from(index)) == Some(&Input::Controller);
    let projected = if lowered.predicate.is_none() && lowered.inputs.is_empty() {
        Some((None, false))
    } else if let Some(ObjectPredicate::CardTypes(mask)) = &lowered.predicate
        && lowered.inputs.is_empty()
    {
        Some((Some(*mask), false))
    } else if let Some(ObjectPredicate::All(parts)) = &lowered.predicate {
        if let [
            ObjectPredicate::CardTypes(mask),
            ObjectPredicate::ControlledByOpponentOf(index),
        ]
        | [
            ObjectPredicate::ControlledByOpponentOf(index),
            ObjectPredicate::CardTypes(mask),
        ] = parts.as_slice()
        {
            (lowered.inputs.len() == 1 && controller(*index)).then_some((Some(*mask), true))
        } else {
            None
        }
    } else {
        None
    };
    let known = crate::PermanentType::ALL
        .iter()
        .fold(0, |mask, kind| mask | kind.runtime_bit());
    projected
        .filter(|(mask, _)| mask.is_none_or(|mask| mask != 0 && mask & !known == 0))
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine(
                    "entry restriction that tests each permanent with a predicate",
                ),
            )
        })
}

/// The atom for "attached to". A host filter that every permanent satisfies
/// has no predicate to nest, so it is refused.
fn attached_to(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    host: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let test = lowering.field("AttachedTo", |lowering| {
        host_test(lowering, scope, inputs, host)
    })?;
    test.map(|test| ObjectPredicate::AttachedTo(Box::new(test)))
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("object that any permanent is attached to"),
            )
        })
}

/// The test of the permanent that "attached to" names. It reads the host, so
/// no zone or arrival of the candidate can come through it.
fn host_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    host: &ir::ObjectFilter,
) -> Lowered<Option<ObjectPredicate>> {
    let outer = std::mem::replace(&mut inputs.host, true);
    let conjunctive = inputs.conjunctive;
    let arrivals = std::mem::replace(&mut inputs.reads.arrivals, false);
    let test = if let ir::ObjectFilter::SameObject(object) = host
        && let ir::ObjectRef::AttachedTo(attachment) = object
    {
        // "Attached to enchanted creature". An unattached source leaves the
        // register invalid and the whole selection empty, so no disjunction
        // and no negation may enclose it.
        if scope.static_value && inputs.reads.source && conjunctive {
            super::attachment::attached_host_object(lowering, scope, object, attachment).map(
                |register| {
                    scope.reads_attached_value = true;
                    let input = inputs.index(Input::Register(register));
                    Some(ObjectPredicate::SameObject(input))
                },
            )
        } else {
            Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("record of the attachments of a departed object"),
            ))
        }
    } else {
        inputs.conjunctive = false;
        if let ir::ObjectFilter::InSet(set) = host
            && let ir::ObjectSet::Zone {
                scope: zone,
                kind: ir::ObjectKind::Permanent | ir::ObjectKind::Any,
                filter,
            } = set.as_ref()
        {
            described_host(lowering, scope, inputs, zone, filter)
        } else {
            lower(lowering, scope, inputs, host)
        }
    };
    inputs.host = outer;
    inputs.conjunctive = conjunctive;
    inputs.reads.arrivals = arrivals;
    test
}

/// "A creature", "a creature you control": the permanents of the battlefield
/// that the host is one of.
fn described_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    zone: &ir::ZoneScope,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<ObjectPredicate>> {
    let controller = match zone {
        ir::ZoneScope::Shared(ir::EventZone::Battlefield) => None,
        ir::ZoneScope::Players {
            zone: ir::EventZone::Battlefield,
            players,
        } => controlled_by(lowering, scope, inputs, players)?,
        ir::ZoneScope::Shared(..) | ir::ZoneScope::Players { .. } => {
            return Err(lowering.refuse(
                "ZoneScope",
                zone,
                NodeCapability::Engine("zone condition in a predicate of this reader"),
            ));
        }
    };
    let described = lower(lowering, scope, inputs, filter)?;
    Ok(all([controller, described]))
}

/// The engine reads an attachment as it is now. A target that an earlier
/// instruction moved needs the attachments it had as it left (rule 608.2h),
/// which no reader of a target gives. A static count reads a source that is
/// on the battlefield.
fn host_object_is_current(
    lowering: &mut Lowering,
    scope: &Scope,
    inputs: &Inputs,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    if !inputs.reads.computed || scope.static_value {
        return Ok(());
    }
    // A static condition is asked while its source is on the battlefield.
    if scope.live_condition && matches!(object, ir::ObjectRef::Source) {
        return Ok(());
    }
    // The visit of damage for each object moves nothing, so its object has
    // the attachments that it has now.
    if let ir::ObjectRef::Bound(id) = object
        && scope
            .loop_object
            .is_some_and(|(binding, _)| binding == id.0)
    {
        return Ok(());
    }
    // The engine reads what a departed source, or the other creature of a
    // block, had attached as it left.
    if matches!(object, ir::ObjectRef::Source | ir::ObjectRef::BlockPair(_)) {
        return Ok(());
    }
    if !matches!(object, ir::ObjectRef::Target { .. }) {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("record of the attachments of a departed object"),
        ));
    }
    let unmoved = scope.emitter.reading_initial_state()
        || scope
            .emitter
            .earlier()
            // The decision of a "may" moves nothing.
            .all(|one| {
                matches!(one, Operation::Choose { .. })
                    || super::filtered_history::moves_nothing(one, false)
            });
    if unmoved {
        Ok(())
    } else {
        Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("attachments of an object after it moved"),
        ))
    }
}

/// A band relation supplies the candidates for a conjunctive battlefield
/// filter. Keep the remaining predicates as a separate, ordinary filter.
/// Disjunction and negation cannot be implemented by narrowing candidates.
fn banded_conjunct<'a>(
    filter: &'a ir::ObjectFilter,
    subject: &mut Option<&'a ir::ObjectRef>,
) -> ir::ObjectFilter {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        ir::ObjectFilter::AllOf(
            parts
                .iter()
                .map(|part| banded_conjunct(part, subject))
                .collect(),
        )
    } else if let ir::ObjectFilter::BandedWith(object) = filter
        && subject.is_none()
    {
        *subject = Some(object);
        ir::ObjectFilter::Any
    } else {
        filter.clone()
    }
}

/// Select a source's bandmates, including from its last-known combat
/// relations when the source has departed before resolution (rule 113.7a).
/// Other reference bindings are refused until their relation snapshot is
/// supplied by their frame.
pub(super) fn banded_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<super::objects::Objects>> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let mut subject = None;
    let remaining = banded_conjunct(filter, &mut subject);
    let subject = subject?;
    Some((|| {
        if !matches!(subject, ir::ObjectRef::Source) {
            return Err(lowering.refuse(
                "ObjectRef",
                subject,
                NodeCapability::Binding("band relation source"),
            ));
        }
        let source = scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    subject,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })?;
        let filter = lowering.field("filter", |lowering| {
            lower_reading(
                lowering,
                scope,
                Reads {
                    source: true,
                    names: true,
                    computed: true,
                    ..Reads::default()
                },
                &remaining,
            )
        })?;
        let tag = scope
            .emitter
            .constant(ObjectRelationKind::CombatBandmate.runtime_tag());
        let candidates = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: candidates,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: vec![source, tag],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        let selected = super::objects::select_matching(
            lowering,
            scope,
            candidates,
            MAXIMUM_BOUNDED_ITEMS,
            filter,
        )?;
        Ok(super::objects::Objects::Set(
            selected,
            MAXIMUM_BOUNDED_ITEMS,
        ))
    })())
}

/// The destruction receipt keeps the departing permanent's type, token
/// status and controller. Check every atom, including negated conditions.
pub(super) fn last_known(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    fn retained(predicate: &ObjectPredicate) -> bool {
        match predicate {
            ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) => parts.iter().all(retained),
            ObjectPredicate::Not(inner) => retained(inner),
            ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Token
            // The record of the object keeps its payment.
            | ObjectPredicate::ManaSpentFrom { .. }
            // And its type line.
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::ControlledBy(_)
            | ObjectPredicate::CardProperty(_) => true,
            ObjectPredicate::Supertype(_)
            | ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
            | ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::Compare { .. }
            | ObjectPredicate::CompareInput { .. }
            | ObjectPredicate::ParityInput { .. }
            | ObjectPredicate::Modified
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::Tapped
            | ObjectPredicate::Attacking
            | ObjectPredicate::Blocking
            | ObjectPredicate::State(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::HasCardTypeInput(_)
            | ObjectPredicate::AttachedTo(_)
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
            | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_) => false,
        }
    }
    let lowered = lower_filter(lowering, scope, filter)?;
    if lowered.predicate.as_ref().is_none_or(retained) {
        Ok(lowered)
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("predicate over a last-known object"),
        ))
    }
}

/// A filter whose caller also supplies the source or handles the named
/// zone. Refuse missing inputs instead of dropping conditions.
pub fn lower_reading(
    lowering: &mut Lowering,
    scope: &mut Scope,
    reads: Reads,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    let mut inputs = Inputs::new(reads);
    let predicate = lower(lowering, scope, &mut inputs, filter)?;
    finish(lowering, filter, predicate, inputs)
}

/// Return the host register separately so the replacement can admit
/// that specific input while refusing other computed values.
pub(super) fn lower_graveyard_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    from_battlefield: bool,
) -> Lowered<(Filter, Option<Register>)> {
    let mut inputs = Inputs::new(Reads {
        source: true,
        ..Reads::default()
    });
    inputs.graveyard_exile_attached_damage = from_battlefield;
    let predicate = lower(lowering, scope, &mut inputs, filter)?;
    let host = inputs.graveyard_exile_attached_source;
    Ok((finish(lowering, filter, predicate, inputs)?, host))
}

/// The filter of a target or of a rule about present objects. It can ask
/// about their places in the current combat.
pub fn lower_target_reading(
    lowering: &mut Lowering,
    scope: &mut Scope,
    reads: Reads,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    let mut inputs = Inputs::new(reads);
    inputs.present = true;
    let predicate = lower(lowering, scope, &mut inputs, filter)?;
    finish(lowering, filter, predicate, inputs)
}

/// The filter of a zone whose scope names the controllers of its objects:
/// on the battlefield, a player's objects are the objects that player
/// controls.
pub fn lower_scoped_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    controllers: Option<&ir::PlayerSet>,
    reads: Reads,
    filter: &ir::ObjectFilter,
) -> Lowered<Filter> {
    let mut inputs = Inputs::new(reads);
    let controller = match controllers {
        None => Ok(None),
        Some(players) => lowering.field("scope", |lowering| {
            lowering.field("players", |lowering| {
                controlled_by(lowering, scope, &mut inputs, players)
            })
        }),
    };
    let predicate = lowering.field("filter", |lowering| {
        lower(lowering, scope, &mut inputs, filter)
    });
    let predicate = all([controller?, predicate?]);
    finish(lowering, filter, predicate, inputs)
}

fn finish(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    predicate: Option<ObjectPredicate>,
    inputs: Inputs,
) -> Lowered<Filter> {
    if predicate.as_ref().is_some_and(|predicate| {
        predicate.nodes() > MAXIMUM_PREDICATE_NODES || predicate.depth() > MAXIMUM_PREDICATE_DEPTH
    }) {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("predicate bound"),
        ));
    }
    Ok(Filter {
        predicate,
        inputs: inputs.values,
        zone: inputs.zone,
    })
}

/// The values a predicate reads, each once, and what the filter asks of its
/// caller beyond the predicate.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the place of the filter"
)]
pub(super) struct Inputs {
    /// Only a battlefield replacement can query the current attachment
    /// as the source of damage dealt to a candidate.
    graveyard_exile_attached_damage: bool,
    graveyard_exile_attached_source: Option<Register>,
    values: Vec<Input>,
    reads: Reads,
    /// A named zone constrains the whole match. It can only be lifted
    /// out of a conjunction.
    conjunctive: bool,
    zone: Option<CardZone>,
    /// The filter being lowered tests the host of an attachment.
    host: bool,
    /// An odd number of negations encloses the filter being lowered.
    negated: bool,
    /// The candidates are objects that are present: the targets of an
    /// ability.
    present: bool,
}

impl Inputs {
    fn new(reads: Reads) -> Self {
        Self {
            values: Vec::new(),
            reads,
            conjunctive: true,
            graveyard_exile_attached_damage: false,
            graveyard_exile_attached_source: None,
            zone: None,
            host: false,
            negated: false,
            present: false,
        }
    }

    fn index(&mut self, input: Input) -> u16 {
        let index = self
            .values
            .iter()
            .position(|known| *known == input)
            .unwrap_or_else(|| {
                self.values.push(input);
                self.values.len() - 1
            });
        u16::try_from(index).expect("a bounded predicate reads few inputs")
    }

    /// The input of a player reference: the ability's controller stays
    /// symbolic.
    pub(super) fn player(
        &mut self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        player: &ir::PlayerRef,
    ) -> Lowered<u16> {
        let input = if let ir::PlayerRef::AbilityController = player {
            Input::Controller
        } else if self.reads.target && attached_defender(scope, player) {
            // The check reads it from the attack of the creature of the event.
            Input::EventPlayer
        } else if self.reads.target && stored_event_player(scope, player) {
            // The read makes the trigger store its player, which the
            // target's check then takes from the ability.
            players::lower_player(lowering, scope, player)?;
            Input::EventPlayer
        } else if self.reads.target
            && attacked_defender(player)
            && let super::bindings::EventPlayer::Defender(defender) = scope.event_player
        {
            // The read makes the trigger keep the defender of the creature
            // of the event, which the target's check takes from the ability.
            let defender = defender.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = super::bindings::EventPlayer::Defender(Some(defender));
            Input::EventPlayer
        } else if self.reads.target && source_defender(player) {
            Input::DefendingPlayer
        } else if self.reads.target && matches!(player, ir::PlayerRef::Active) {
            Input::ActivePlayer
        } else {
            Input::Register(players::lower_player(lowering, scope, player)?)
        };
        Ok(self.index(input))
    }
}

/// "Defending player" where the attached creature attacks (rule 508.5): the
/// trigger keeps that creature and not the player.
fn attached_defender(scope: &Scope, player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::DefendingPlayerOf(attacker)
        if matches!(attacker.as_ref(), ir::ObjectRef::EventSubject))
        && scope.subject_role == super::event_subject::Role::AttachedAttacker
}

/// "Defending player" of the attack of the creature of the event (508.5).
fn attacked_defender(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::DefendingPlayerOf(attacker)
        if matches!(attacker.as_ref(), ir::ObjectRef::EventSubject))
}

/// "Defending player" of the source's own attack (rule 508.5).
fn source_defender(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::DefendingPlayerOf(attacker)
        if matches!(attacker.as_ref(), ir::ObjectRef::Source))
}

/// Whether `player` is the player that the trigger of this body stores first:
/// the player of the event, or the defender of the source's attack.
pub(super) fn stored_event_player(scope: &Scope, player: &ir::PlayerRef) -> bool {
    match player {
        // An attack on another player stores only the attacked player.
        ir::PlayerRef::EventSubject => !matches!(
            scope.event_player,
            super::bindings::EventPlayer::GroupAttacked(_)
        ),
        // The other player of an observed attack is the one attacked.
        ir::PlayerRef::EventOtherPlayer => matches!(
            scope.event_player,
            super::bindings::EventPlayer::Defender(_)
                | super::bindings::EventPlayer::GroupDefender(_)
                | super::bindings::EventPlayer::GroupAttacked(_)
        ),
        // A targeting or activation event stores the controller of the
        // spell or ability as its player.
        ir::PlayerRef::ControllerOf(object) => {
            matches!(object.as_ref(), ir::ObjectRef::EventStackObject)
                && matches!(
                    scope.event_player,
                    super::bindings::EventPlayer::Requested | super::bindings::EventPlayer::Read(_)
                )
        }
        ir::PlayerRef::DefendingPlayerOf(attacker) => {
            matches!(attacker.as_ref(), ir::ObjectRef::Source)
                && matches!(
                    scope.event_player,
                    super::bindings::EventPlayer::Defender(_)
                )
        }
        ir::PlayerRef::Performer(_)
        | ir::PlayerRef::Primitive { .. }
        | ir::PlayerRef::FirstWilling(_)
        | ir::PlayerRef::WardPayer
        | ir::PlayerRef::Affected
        | ir::PlayerRef::EnchantedBy(_)
        | ir::PlayerRef::DeclaringPlayer
        | ir::PlayerRef::AbilityController
        | ir::PlayerRef::Active
        | ir::PlayerRef::OwnerOf(_)
        | ir::PlayerRef::CasterOf(_)
        | ir::PlayerRef::Target { .. }
        | ir::PlayerRef::Chosen
        | ir::PlayerRef::Bound(_)
        | ir::PlayerRef::OneOf(_)
        | ir::PlayerRef::ModeChooser
        | ir::PlayerRef::PlayerOrControllerOf(_)
        | ir::PlayerRef::ClashOpponent
        | ir::PlayerRef::GiftedPlayer
        | ir::PlayerRef::Acting
        | ir::PlayerRef::Seat { .. }
        | ir::PlayerRef::AttackingPlayer
        | ir::PlayerRef::DefendingPlayer
        | ir::PlayerRef::Holder(_)
        | ir::PlayerRef::Extreme { .. }
        | ir::PlayerRef::SoleTargetOf(_)
        | ir::PlayerRef::Named { .. }
        | ir::PlayerRef::Prior(_)
        | ir::PlayerRef::NotedFor(_)
        | ir::PlayerRef::OtherChosen(_)
        | ir::PlayerRef::InChosenDirection { .. }
        | ir::PlayerRef::AsOf { .. }
        | ir::PlayerRef::ClashWinner => false,
    }
}

/// Rule 201.5: "another" and "this" compare with the source of the ability.
const SOURCE_UNREAD: &str = "identity of the source in a predicate of this reader";

/// The test that a nested filter does not match.
fn negated(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    inner: &ir::ObjectFilter,
) -> Lowered<ObjectPredicate> {
    let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
    inputs.negated = !inputs.negated;
    let inner = lowering.field("Not", |lowering| lower(lowering, scope, inputs, inner));
    inputs.conjunctive = conjunctive;
    inputs.negated = !inputs.negated;
    let Some(inner) = inner? else {
        // An empty predicate is not valid, so none states "nothing".
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("a selection that matches no object"),
        ));
    };
    Ok(ObjectPredicate::Not(Box::new(inner)))
}

/// A fact about an object that the engine does not hold.
fn lacks<T>(lowering: &mut Lowering, filter: &ir::ObjectFilter, gap: &'static str) -> Lowered<T> {
    Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<ObjectPredicate>> {
    Ok(Some(match filter {
        ir::ObjectFilter::Any => return Ok(None),
        ir::ObjectFilter::AllOf(filters) => {
            let members = lowering.each("AllOf", filters, |lowering, filter| {
                if stack::implied_activated_ability(filters, filter) {
                    return Ok(None);
                }
                if inputs.reads.stack && stack::targets_only(filters, filter) {
                    return Ok(Some(ObjectPredicate::State(ObjectStateFact::OneTarget)));
                }
                lower(lowering, scope, inputs, filter)
            })?;
            return Ok(all(members));
        }
        // A permanent that entered this turn with the record paid the cost
        // in this turn. A spell on the stack has not entered.
        ir::ObjectFilter::State(ir::ObjectState::CostPaidThisTurn(cost)) if !inputs.reads.stack => {
            return Ok(all(vec![
                Some(ObjectPredicate::State(filter_state::paid_this_turn(
                    lowering, filter, *cost,
                )?)),
                Some(ObjectPredicate::State(ObjectStateFact::EnteredThisTurn)),
            ]));
        }
        ir::ObjectFilter::State(state)
            if let Some(property) = filter_state::card_property(*state) =>
        {
            ObjectPredicate::CardProperty(property)
        }
        ir::ObjectFilter::State(ir::ObjectState::BlockedThisTurn) => {
            history::blocked(PairRole::Actor)
        }
        ir::ObjectFilter::State(state) => {
            ObjectPredicate::State(filter_state::lower(lowering, filter, *state, inputs.reads)?)
        }
        // Rules 115.1, 601.2c and 707.10: facts of the announcement.
        ir::ObjectFilter::TargetsAny(recipients) => {
            stack::targets(lowering, scope, inputs, filter, recipients)?
        }
        ir::ObjectFilter::Cast { by, from } => {
            stack::cast(lowering, scope, inputs, filter, by.as_ref(), from.as_ref())?
        }
        ir::ObjectFilter::HasActivatedAbility(abilities) => {
            stack::activated_ability(lowering, inputs, filter, abilities)?
        }
        // Rules 113.1 and 113.7a: what kind of stack object, and the source
        // of an ability.
        ir::ObjectFilter::OnStack(kind) => stack::kind(lowering, inputs, filter, *kind)?,
        ir::ObjectFilter::AbilityOf(source) => {
            stack::ability_of(lowering, scope, inputs, filter, source)?
        }
        ir::ObjectFilter::AnyOf(filters) if filters.is_empty() => {
            return lacks(
                lowering,
                filter,
                "predicate over an empty list of alternatives",
            );
        }
        ir::ObjectFilter::AnyOf(filters) => {
            let conjunctive = std::mem::replace(&mut inputs.conjunctive, false);
            let members = lowering.each("AnyOf", filters, |lowering, filter| {
                lower(lowering, scope, inputs, filter)
            });
            inputs.conjunctive = conjunctive;
            return Ok(any(members?));
        }
        // Rule 201.5. "Another" negates this identity check. The target
        // frame supplies the source directly, while a body binds an object
        // parameter. Only the program that performs the predicate can also
        // name a target or the event's object.
        // "Your Ring-bearer" is a creature you control with the
        // designation (rule 701.54e). It names no one earlier object.
        ir::ObjectFilter::SameObject(ir::ObjectRef::RingBearer(
            player @ ir::PlayerRef::AbilityController,
        )) => {
            let you = inputs.player(lowering, scope, player)?;
            ObjectPredicate::All(vec![
                ObjectPredicate::State(vizier_rules::ObjectStateFact::RingBearer),
                ObjectPredicate::ControlledBy(you),
            ])
        }
        // A stored test names no permanent beside its source. The permanent
        // that the source is attached to is the one that has the source
        // attached, which the test asks of each candidate (rule 301.5).
        ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(attachment))
            if !inputs.reads.computed
                && inputs.reads.source
                && matches!(attachment.as_ref(), ir::ObjectRef::Source) =>
        {
            let input = inputs.index(Input::Source);
            ObjectPredicate::HasAttached(Box::new(ObjectPredicate::SameObject(input)))
        }
        ir::ObjectFilter::SameObject(object) => {
            same_object(lowering, scope, inputs, filter, object)?
        }
        // Rules 201.2a and 608.2h. An object that left is read as it last
        // was.
        ir::ObjectFilter::SharesNameWith(object) => {
            let quality = SharedQuality::Of(ObjectQuality::Name);
            shares::one(lowering, scope, inputs, filter, quality, object)?
        }
        ir::ObjectFilter::SharesColorWith(object) => {
            let quality = SharedQuality::Of(ObjectQuality::Color);
            shares::one(lowering, scope, inputs, filter, quality, object)?
        }
        ir::ObjectFilter::Shares { property, with } => {
            shares::property_of(lowering, scope, inputs, filter, property, with)?
        }
        ir::ObjectFilter::SharesTypeFrom { types, with } => {
            let quality = shares::card_types(lowering, filter, types)?;
            shares::one(lowering, scope, inputs, filter, quality, with)?
        }
        ir::ObjectFilter::SharesNameWithAny(set) => {
            let compared = (SharedQuality::Of(ObjectQuality::Name), SharedWith::AnyOf);
            shares::set(lowering, scope, inputs, filter, compared, set)?
        }
        ir::ObjectFilter::SharesColorWithAny(set) => {
            let compared = (SharedQuality::Of(ObjectQuality::Color), SharedWith::AnyOf);
            shares::set(lowering, scope, inputs, filter, compared, set)?
        }
        ir::ObjectFilter::SharesNameWithAnother(set) => {
            let compared = (
                SharedQuality::Of(ObjectQuality::Name),
                SharedWith::AnotherOf,
            );
            shares::set(lowering, scope, inputs, filter, compared, set)?
        }
        ir::ObjectFilter::SharesWithAny { property, with } => {
            let quality = shares::quality(lowering, property)?;
            shares::any_of(lowering, scope, inputs, filter, quality, with)?
        }
        ir::ObjectFilter::SharesWithEach { .. } => {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("a quality shared with each object of a set"),
            ));
        }
        ir::ObjectFilter::SharesMostCommonColor(set) => {
            let compared = (
                SharedQuality::Of(ObjectQuality::Color),
                SharedWith::MostCommonOf,
            );
            shares::set(lowering, scope, inputs, filter, compared, set)?
        }
        ir::ObjectFilter::MostCommonCreatureTypeIn(player) => {
            shares::most_common_in_library(lowering, scope, inputs, filter, player)?
        }
        ir::ObjectFilter::MatchesAnyCreatureType { allowed } => {
            shares::any_creature_type(lowering, inputs, filter, allowed)?
        }
        // Rules 301.5 and 303.4. The nested filter describes the host.
        ir::ObjectFilter::AttachedTo(host) => attached_to(lowering, scope, inputs, filter, host)?,
        ir::ObjectFilter::Not(inner) => negated(lowering, scope, inputs, filter, inner)?,
        // A target over spells and permanents tells a permanent from a spell
        // by its zone.
        ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
            if inputs.reads.spell_or_permanent =>
        {
            ObjectPredicate::Not(Box::new(ObjectPredicate::OnStack(
                vizier_rules::StackFact::Spell,
            )))
        }
        ir::ObjectFilter::InZone(zone) => {
            return lowering.field("InZone", |lowering| {
                in_zone(lowering, scope, inputs, filter, zone)
            });
        }
        ir::ObjectFilter::ArrivedThisTurn { from } => {
            history::arrival(lowering, inputs, filter, from.as_ref())?
        }
        ir::ObjectFilter::InSet(set) => sets::member(lowering, scope, inputs, filter, set)?,
        // "If a creature is dealt damage this way" (rules 608.2c and 120.6).
        ir::ObjectFilter::DamagedBy(result) => {
            damaged_by(lowering, scope, inputs, filter, result.0)?
        }
        ir::ObjectFilter::Extreme {
            among,
            property,
            highest,
        } => {
            let extreme = (among.as_ref(), property, *highest);
            sets::extreme(lowering, scope, inputs, filter, extreme)?
        }
        ir::ObjectFilter::BlockingAny(other) => {
            attacks::block_any(lowering, scope, inputs, filter, BlockRole::Blocker, other)?
        }
        ir::ObjectFilter::BlockedByAny(other) => {
            attacks::block_any(lowering, scope, inputs, filter, BlockRole::Blocked, other)?
        }
        ir::ObjectFilter::PairedWith(member) => {
            attacks::paired_with(lowering, scope, inputs, filter, member)?
        }
        ir::ObjectFilter::HasAttached(test) => {
            sets::has_attached(lowering, scope, inputs, filter, test)?
        }
        ir::ObjectFilter::AttachedToPlayer(player) => {
            sets::attached_to_player(lowering, scope, inputs, filter, player)?
        }
        ir::ObjectFilter::History { event, window } => {
            history::history(lowering, scope, inputs, filter, (event, window))?
        }
        ir::ObjectFilter::BlockingObject(other) => {
            attacks::block(lowering, scope, inputs, filter, BlockRole::Blocker, other)?
        }
        ir::ObjectFilter::BlockedByObject(other) => {
            attacks::block(lowering, scope, inputs, filter, BlockRole::Blocked, other)?
        }
        ir::ObjectFilter::CardType(card_type) => {
            let card_type = vocabulary::card_type(card_type).ok_or_else(|| {
                lowering.refuse(
                    "CardType",
                    card_type,
                    NodeCapability::Engine("a card type without a runtime type bit"),
                )
            })?;
            ObjectPredicate::CardTypes(card_type.runtime_bit())
        }
        ir::ObjectFilter::Supertype(supertype) => {
            ObjectPredicate::Supertype(vocabulary::supertype(supertype).runtime_tag())
        }
        ir::ObjectFilter::Chosen(kind) => chosen(lowering, scope, inputs, filter, *kind)?,
        ir::ObjectFilter::Subtype(subtype) => {
            let name = lowering.field("Subtype", |lowering| {
                let name = if inputs.reads.card_subtypes {
                    vocabulary::spell_subtype_name(subtype)
                } else {
                    vocabulary::permanent_subtype_name(subtype)
                };
                name.ok_or_else(|| {
                    lowering.refuse("SubType", subtype, vocabulary::unnamed_subtype(subtype))
                })
            })?;
            ObjectPredicate::Subtype(inputs.index(Input::Subtype(name.to_owned())))
        }
        ir::ObjectFilter::Color(color) => {
            match lowering.field("Color", |lowering| vocabulary::color(lowering, color))? {
                Some(color) => {
                    let mut colors = ColorSet::default();
                    colors.insert(color);
                    ObjectPredicate::Colors(colors.bits())
                }
                None => ObjectPredicate::Colorless,
            }
        }
        ir::ObjectFilter::Colorless => ObjectPredicate::Colorless,
        ir::ObjectFilter::AttackingDefender(defenders) => {
            attacks::defender(lowering, scope, inputs, defenders)?
        }
        ir::ObjectFilter::HasKeywordFamily(family) => keywords::family(lowering, inputs, family)?,
        // Changeling that the card prints or that an effect gives.
        ir::ObjectFilter::HasKeyword(ir::Keyword::Changeling) => {
            ObjectPredicate::Keyword(crate::GrantedKeyword::Changeling.runtime_tag())
        }
        ir::ObjectFilter::HasKeyword(ir::Keyword::Flash) => {
            ObjectPredicate::Keyword(crate::GrantedKeyword::Flash.runtime_tag())
        }
        ir::ObjectFilter::HasKeyword(keyword) => {
            let keyword = lowering.field("HasKeyword", |lowering| {
                super::keyword::granted(lowering, keyword)
            })?;
            ObjectPredicate::Keyword(keyword.runtime_tag())
        }
        ir::ObjectFilter::ControlledBy(players) => {
            return lowering.field("ControlledBy", |lowering| {
                controlled_by(lowering, scope, inputs, players)
            });
        }
        ir::ObjectFilter::OwnedBy(players) => {
            return lowering.field("OwnedBy", |lowering| {
                owned_by(lowering, scope, inputs, players)
            });
        }
        ir::ObjectFilter::Property { property, test } => {
            property_test(lowering, scope, inputs, property, test)?
        }
        ir::ObjectFilter::Modified => ObjectPredicate::Modified,
        ir::ObjectFilter::Counters {
            kind,
            comparison,
            value,
        } => counter_test(lowering, filter, kind.as_ref(), comparison, value)?,
        // CR 201.2: compare current names with the literal printed in the
        // instruction. This need not be the name of the source or a card
        // included in the current pack.
        ir::ObjectFilter::Name(name) if inputs.reads.names && !name.trim().is_empty() => {
            card_name(lowering, name)
        }
        ir::ObjectFilter::Name(..) => {
            return lacks(lowering, filter, "card name in a predicate of this reader");
        }
        ir::ObjectFilter::Condition(condition) => {
            candidate_condition(lowering, scope, inputs, filter, condition)?
        }
        ir::ObjectFilter::HasBasicLandType => ObjectPredicate::HasBasicLandType,
        // "If mana from a Treasure was spent". In an activated ability the
        // words ask about the activation (rule 602.2b): the grammar gives the
        // ability's source as their object.
        ir::ObjectFilter::ManaSpentFrom(sources) => {
            let test = lowering.field("ManaSpentFrom", |lowering| {
                lower(lowering, scope, inputs, sources)
            })?;
            let Some(test) = test.filter(mana_source::is_read) else {
                return lacks(lowering, filter, "quality of a source of mana");
            };
            ObjectPredicate::ManaSpentFrom {
                activation: scope.resolution == super::bindings::Resolution::Activated,
                source: Box::new(test),
            }
        }
        ir::ObjectFilter::Token => ObjectPredicate::Token,
        ir::ObjectFilter::Tapped => ObjectPredicate::Tapped,
        ir::ObjectFilter::Attacking => ObjectPredicate::Attacking,
        ir::ObjectFilter::Blocking => ObjectPredicate::Blocking,
        ir::ObjectFilter::Primitive { .. }
        | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
        | ir::ObjectFilter::ExiledWith(..)
        | ir::ObjectFilter::CreatedWith(..)
        | ir::ObjectFilter::MadeBy(..)
        | ir::ObjectFilter::WasAttachedTo(..)
        | ir::ObjectFilter::AttachedCount { .. }
        | ir::ObjectFilter::InPile(..)
        | ir::ObjectFilter::IsCard
        | ir::ObjectFilter::EnteredFrom(..)
        | ir::ObjectFilter::DealtExcessBy(..)
        | ir::ObjectFilter::AttackingSame(..)
        | ir::ObjectFilter::NameMatches(..)
        | ir::ObjectFilter::NthCast { .. }
        | ir::ObjectFilter::KickedWith(..)
        | ir::ObjectFilter::ChosenFilter
        | ir::ObjectFilter::ManaSpent { .. }
        | ir::ObjectFilter::AlternateCostPaid(..)
        | ir::ObjectFilter::ManaCostIs(..)
        | ir::ObjectFilter::ManaSymbolInCost(..)
        | ir::ObjectFilter::BandedWith(..)
        | ir::ObjectFilter::ProtectedBy(..)
        | ir::ObjectFilter::NameFirstPrintedIn(..)
        | ir::ObjectFilter::InStartingDeck(..)
        | ir::ObjectFilter::CanTargetOnly(..)
        | ir::ObjectFilter::WouldDestroy(..)
        | ir::ObjectFilter::TargetableBy(..)
        | ir::ObjectFilter::CouldEnchant(..)
        | ir::ObjectFilter::CouldProduce(..)
        | ir::ObjectFilter::CouldProduceManaOf(..)
        | ir::ObjectFilter::ExiledBy { .. }
        | ir::ObjectFilter::Noted(..)
        | ir::ObjectFilter::ChosenBy { .. }
        | ir::ObjectFilter::ChosenOn { .. }
        | ir::ObjectFilter::DraftNoted(..)
        | ir::ObjectFilter::InSector(..)
        | ir::ObjectFilter::NthChosen(..)
        | ir::ObjectFilter::CastFromAmong(..)
        | ir::ObjectFilter::TargetCount(..)
        | ir::ObjectFilter::SharesColorWithMana(..)
        | ir::ObjectFilter::ManaCostPayableWith(..)
        | ir::ObjectFilter::TargetedBy(..)
        | ir::ObjectFilter::ColorOutsideCommanderIdentity(..)
        | ir::ObjectFilter::CouldBeEnchantedBy(..)
        | ir::ObjectFilter::AssimilatedWith(..)
        | ir::ObjectFilter::CommanderOf(..)
        | ir::ObjectFilter::RepresentsCharacter(..)
        | ir::ObjectFilter::PrintingHas(..)
        | ir::ObjectFilter::CastPaymentParticipant { .. }
        | ir::ObjectFilter::RepresentsAnimal(..)
        | ir::ObjectFilter::RepresentsCharacterTrait(..)
        | ir::ObjectFilter::NameFromChoice(..)
        | ir::ObjectFilter::IllustratedByChoice(..)
        | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
        | ir::ObjectFilter::HasReminderText
        | ir::ObjectFilter::ControlledContinuouslySince { .. }
        | ir::ObjectFilter::SameCard(..)
        | ir::ObjectFilter::HasDefinedCharacteristics => {
            let gap = NodeCapability::Engine(gaps::gap(filter));
            return Err(lowering.refuse("ObjectFilter", filter, gap));
        }
    }))
}

/// "... that was dealt damage this way": the objects that the earlier
/// instruction of this resolution damaged.
fn damaged_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    result: u32,
) -> Lowered<ObjectPredicate> {
    let damaged = inputs
        .reads
        .computed
        .then(|| super::performed::damaged(scope, result))
        .flatten();
    let Some(damaged) = damaged else {
        let gap = NodeCapability::Engine(gaps::gap(filter));
        return Err(lowering.refuse("ObjectFilter", filter, gap));
    };
    Ok(ObjectPredicate::InSet {
        input: inputs.index(Input::Register(damaged)),
    })
}

/// A test against a choice: of this resolution or of the entry of the source.
fn chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    kind: ir::ValueKind,
) -> Lowered<ObjectPredicate> {
    use super::chosen_filter::Read;
    let named = inputs.reads.source;
    Ok(
        match super::chosen_filter::read(lowering, scope, named, filter, kind)? {
            Read::Subtype(register) => {
                ObjectPredicate::Subtype(inputs.index(Input::Register(register)))
            }
            Read::Color(register) => {
                ObjectPredicate::HasColorInput(inputs.index(Input::Register(register)))
            }
            Read::CardName(register) => {
                ObjectPredicate::HasCardNameInput(inputs.index(Input::Register(register)))
            }
            Read::CardType(register) => {
                ObjectPredicate::HasCardTypeInput(inputs.index(Input::Register(register)))
            }
            Read::Entry(kind) => ObjectPredicate::ChosenBySource {
                kind,
                source: inputs.index(Input::Source),
            },
        },
    )
}

/// The operand that this test cannot read.
fn unnamed_operand(object: &ir::ObjectRef) -> &'static str {
    use ir::ObjectRef as O;
    if matches!(object, O::Target { .. }) {
        "announced target as an operand of this test"
    } else if matches!(object, O::EventSubject) {
        "the event's object as an operand of this test"
    } else if matches!(object, O::EventOther) {
        "second object of the event as an operand of this test"
    } else if matches!(object, O::GrantingObject) {
        "granting object as an operand of this test"
    } else if matches!(object, O::SoleTargetOf(..)) {
        "sole target of another spell"
    } else if matches!(object, O::Earlier { .. }) {
        "record of an earlier object"
    } else if matches!(object, O::Damage(..)) {
        "object of a damage event as an operand of this test"
    } else if matches!(
        object,
        O::AttachedTo(..) | O::AttachedToCurrentOrLastKnown(..)
    ) {
        "attached permanent as an operand of this test"
    } else {
        "object that no operand of this test names"
    }
}

/// A test of the counters on a candidate against a fixed number.
fn counter_test(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    kind: Option<&oracle_ir::counter::CounterKind>,
    comparison: &ir::Comparison,
    value: &ir::Expr,
) -> Lowered<ObjectPredicate> {
    let ir::Expr::Constant(value) = value else {
        return lacks(lowering, filter, "computed counter bound");
    };
    if let Some(kind) = kind {
        let kind = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
        let comparison = fixed_comparison(lowering, comparison)?;
        return Ok(ObjectPredicate::CounterCount {
            kind: Some(kind),
            comparison,
            value: *value,
        });
    }
    if matches!(
        (comparison, value),
        (ir::Comparison::Greater | ir::Comparison::NotEqual, 0)
            | (ir::Comparison::GreaterOrEqual, 1)
    ) {
        return Ok(ObjectPredicate::HasCounter);
    }
    // "Three or more counters on it" counts every kind together.
    Ok(ObjectPredicate::CounterCount {
        kind: None,
        comparison: fixed_comparison(lowering, comparison)?,
        value: *value,
    })
}

/// Whether a candidate is the named object (rule 201.5).
fn same_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    object: &ir::ObjectRef,
) -> Lowered<ObjectPredicate> {
    if !inputs.reads.source {
        return lacks(lowering, filter, SOURCE_UNREAD);
    }
    if inputs.host {
        host_object_is_current(lowering, scope, inputs, object)?;
    }
    // An earlier object is a set that can be empty, and no candidate
    // is in an empty set (rule 609.3).
    if inputs.reads.computed
        && matches!(
            object,
            ir::ObjectRef::Result { .. }
                | ir::ObjectRef::Query { .. }
                | ir::ObjectRef::SoleTargetOf(..)
        )
        && let Some(held) = super::references::held(lowering, scope, object)
    {
        return Ok(match held? {
            super::references::Held::Set(set) => ObjectPredicate::InSet {
                input: inputs.index(Input::Register(set)),
            },
            super::references::Held::Object(object) => {
                ObjectPredicate::SameObject(inputs.index(Input::Register(object)))
            }
        });
    }
    if inputs.reads.computed
        && let Some(set) = super::object_condition::optional_group(scope, object)
    {
        return Ok(ObjectPredicate::InSet {
            input: inputs.index(Input::Register(set)),
        });
    }
    // An unattached source has no "equipped creature". A conjunction with
    // that test then selects nothing, but an alternative or a negation must
    // still test the candidate. A static value and a live condition read the
    // host themselves.
    if inputs.reads.computed
        && !inputs.conjunctive
        && !scope.static_value
        && !scope.live_condition
        // A scheduled body holds the host that its creator captured.
        && super::object_refs::scheduled(scope, object).is_none()
        && let ir::ObjectRef::AttachedTo(attachment)
        | ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object
        && matches!(attachment.as_ref(), ir::ObjectRef::Source)
    {
        let set = super::attachment::attached_host_set(lowering, scope, object, attachment)?;
        return Ok(ObjectPredicate::InSet {
            input: inputs.index(Input::Register(set)),
        });
    }
    // A joined observer may retain only the source identity. Do not make
    // this binding available to filters that inspect its properties or state.
    let input = if inputs.reads.computed
        && matches!(object, ir::ObjectRef::Source)
        && scope.bindings.source == super::bindings::SourceBinding::IdentityOnly
    {
        Input::Register(scope.source_identity().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?)
    } else {
        object_input(lowering, scope, inputs.reads.computed, object)?
    };
    Ok(ObjectPredicate::SameObject(inputs.index(input)))
}

/// "With power greater than its base power" compares two numbers of the
/// candidate, which the state fact of that name states (rule 208.4b).
fn power_above_base(property: &ir::Property, test: &ir::NumberTest) -> bool {
    matches!(property, ir::Property::Power)
        && matches!(
            test,
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::ObjectProperty {
                    information: ir::Information::CurrentOrLastKnown,
                    object: ir::ObjectRef::Candidate,
                    property: ir::Property::BasePower,
                },
            }
        )
}

fn property_tests(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    property: &ir::Property,
    tests: &[ir::NumberTest],
) -> Lowered<Vec<ObjectPredicate>> {
    lowering.each("test", tests, |lowering, test| {
        property_test(lowering, scope, inputs, property, test)
    })
}

/// A test of a printed or current number of the candidate.
fn property_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    property: &ir::Property,
    test: &ir::NumberTest,
) -> Lowered<ObjectPredicate> {
    // "Mana value 2 or 3": the candidate passes one of the comparisons, or
    // all of them.
    match test {
        ir::NumberTest::AnyOf(tests) if !tests.is_empty() => {
            return property_tests(lowering, scope, inputs, property, tests)
                .map(ObjectPredicate::Any);
        }
        ir::NumberTest::AllOf(tests) if !tests.is_empty() => {
            return property_tests(lowering, scope, inputs, property, tests)
                .map(ObjectPredicate::All);
        }
        ir::NumberTest::Compare { .. }
        | ir::NumberTest::AnyOf(_)
        | ir::NumberTest::AllOf(_)
        | ir::NumberTest::AnyProperty { .. } => {}
    }
    if power_above_base(property, test) {
        return Ok(ObjectPredicate::State(ObjectStateFact::PowerAboveBase));
    }
    let number = lowering.field("property", |lowering| property_number(lowering, property));
    if let ir::NumberTest::Compare {
        comparison: ir::Comparison::SameParity,
        value: ir::Expr::ChosenParity,
    } = test
        && inputs.reads.computed
        && let Some(chosen) = scope.chosen_parity
    {
        super::listed_choice::read(scope, chosen);
        return Ok(ObjectPredicate::ParityInput {
            number: number?,
            input: inputs.index(Input::Register(chosen)),
        });
    }
    if let ir::NumberTest::Compare { comparison, value } = test
        && let Some(parity) = printed_parity(comparison, value)
        && inputs.reads.computed
    {
        let held = lowering.field("test", |lowering| {
            super::values::lower_int(lowering, scope, &ir::Expr::Constant(parity))
        });
        return Ok(ObjectPredicate::ParityInput {
            number: number?,
            input: inputs.index(Input::Register(held?)),
        });
    }
    // "Mana value of the chosen quality", of the parity that the source chose
    // as it entered (rule 607.2d).
    // "Without mana value of the chosen quality" is the other parity.
    if let ir::NumberTest::Compare {
        comparison: comparison @ (ir::Comparison::SameParity | ir::Comparison::DifferentParity),
        value: ir::Expr::ChosenParity,
    } = test
        && inputs.reads.source
        && scope.chosen_parity.is_none()
        && number == Ok(vizier_rules::ObjectNumber::ManaValue)
        && super::chosen_filter::declared(lowering, crate::EntryValueKind::Parity)
    {
        let chosen = ObjectPredicate::ChosenBySource {
            kind: crate::EntryValueKind::Parity,
            source: inputs.index(Input::Source),
        };
        return Ok(if matches!(comparison, ir::Comparison::DifferentParity) {
            ObjectPredicate::Not(Box::new(chosen))
        } else {
            chosen
        });
    }
    let reads = inputs.reads;
    let negated = inputs.negated;
    let compared = lowering.field("test", |lowering| {
        numeric_test(lowering, scope, reads, test)
    });
    let (number, (comparison, bound)) = (number?, compared?);
    Ok(match bound {
        Bound::Printed(value) => ObjectPredicate::Compare {
            number,
            comparison,
            value,
        },
        Bound::Computed(value) => ObjectPredicate::CompareInput {
            number,
            comparison,
            input: inputs.index(Input::Register(value)),
        },
        // Before X is chosen the engine accepts every candidate of this atom,
        // which a negation would turn into none.
        Bound::Announced if negated => {
            return Err(lowering.refuse(
                "NumberTest",
                test,
                NodeCapability::Engine("negated comparison with the announced X of a target"),
            ));
        }
        Bound::Announced => ObjectPredicate::CompareInput {
            number,
            comparison,
            input: inputs.index(Input::ChosenX),
        },
        Bound::Counted(value) => ObjectPredicate::CompareInput {
            number,
            comparison,
            input: inputs.index(Input::Counted(value)),
        },
        Bound::Captured => ObjectPredicate::CompareInput {
            number,
            comparison,
            input: inputs.index(Input::EventAmount),
        },
        Bound::EventObject(read) => ObjectPredicate::CompareInput {
            number,
            comparison,
            input: inputs.index(Input::EventObject(read)),
        },
    })
}

/// The input of an atom that reads another object. Only the program that
/// performs the predicate can name a target or the event's object.
fn object_input(
    lowering: &mut Lowering,
    scope: &mut Scope,
    computed: bool,
    object: &ir::ObjectRef,
) -> Lowered<Input> {
    if super::objects::is_source(scope, object) && !matches!(object, ir::ObjectRef::EventSubject) {
        return Ok(Input::Source);
    }
    if matches!(object, ir::ObjectRef::Affected) && lowering.affected_is_source {
        return Ok(Input::Source);
    }
    // "When this creature dies, return another target card": the card that
    // the departed source became (rule 400.7).
    if !computed
        && scope.bindings.source_departed()
        && let ir::ObjectRef::Query { objects, index: 0 } = object
        && super::event_successor::card_zone(scope.event_successor_zone, objects).is_some()
    {
        return Ok(Input::SourceSuccessor);
    }
    // "When a creature dies, return another card": the card that the object
    // of the event became (rule 400.7).
    if !computed
        && let ir::ObjectRef::Query { objects, index: 0 } = object
        && super::event_successor::card_zone(scope.event_successor_zone, objects).is_some()
    {
        return Ok(Input::EventSuccessor);
    }
    // "When you cast this spell": the spell that was cast is the source.
    if matches!(object, ir::ObjectRef::EventSubject)
        && scope.subject_role == super::event_subject::Role::OwnCast
    {
        // A program that binds no source object reads the spell that the
        // event saw.
        if computed && scope.source_object().is_none() {
            return Ok(Input::Register(super::stack_target::observed_spell(scope)));
        }
        return Ok(Input::Source);
    }
    // "Another spell" in the condition of "when you cast this spell": the
    // spell is the source, also where the condition reads its payment.
    if matches!(object, ir::ObjectRef::EventSubject) && scope.condition_source_subject {
        return Ok(Input::Source);
    }
    // "Sacrifice it" and "other than that creature" of an event of the source.
    if matches!(object, ir::ObjectRef::EventSubject)
        && (scope.event_is_source || scope.scheduled_source_subject)
        && scope.event_subject.is_none()
        && scope.observed_permanent.is_none()
    {
        return Ok(Input::Source);
    }
    // A scheduled body holds the host that its creator captured.
    if computed
        && let ir::ObjectRef::AttachedToCurrentOrLastKnown(_) = object
        && let Some(target) = super::object_refs::scheduled(scope, object)
    {
        return Ok(Input::Register(super::object_refs::object_of(
            scope, target,
        )));
    }
    if let ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object {
        return super::attachment::attached_host_object(lowering, scope, object, attachment)
            .map(Input::Register);
    }
    if computed && let Some(object) = super::object_condition::identity(scope, object) {
        return Ok(Input::Register(object));
    }
    if computed && let Some(object) = super::object_refs::event_object(scope, object) {
        return Ok(Input::Register(object));
    }
    // "Other Mountains" in a condition of an entry: the observer's object.
    if computed && matches!(object, ir::ObjectRef::EventSubject) && scope.condition_object {
        return Ok(Input::Register(super::condition_frame::event_object(scope)));
    }
    // A delayed body holds the object of its creator's event as a target.
    if computed
        && matches!(object, ir::ObjectRef::EventSubject)
        && scope.delayed_captured
        && let Some(target) = scope.event_subject
    {
        return Ok(Input::Register(super::object_refs::object_of(
            scope, target,
        )));
    }
    if computed && let Some(item) = super::object_refs::visited_object(scope, object) {
        return Ok(Input::Register(item));
    }
    if computed
        && matches!(object, ir::ObjectRef::Affected)
        && let Some(item) = scope.affected_item
    {
        return Ok(Input::Register(item));
    }
    // The permanent that grants this ability (rule 113.7a).
    if computed
        && matches!(object, ir::ObjectRef::GrantingObject)
        && let Some(origin) = super::object_refs::granting_object(scope)
    {
        return Ok(Input::Register(origin));
    }
    // The other creature of a block pair, and the permanent that the source
    // is or was attached to (rule 608.2h).
    if computed
        && (matches!(object, ir::ObjectRef::BlockPair(..))
            || matches!(object, ir::ObjectRef::AttachedTo(attachment)
                if matches!(attachment.as_ref(), ir::ObjectRef::Source)))
    {
        return super::object_refs::known(lowering, scope, object).map(Input::Register);
    }
    // "The chosen creature" of the source that chose it as it entered.
    if computed
        && matches!(object, ir::ObjectRef::Chosen)
        && super::chosen_filter::declared(lowering, crate::EntryValueKind::OtherCreature)
    {
        return super::object_refs::known(lowering, scope, object).map(Input::Register);
    }
    // "The sacrificed creature" and "the exiled card": the object that a
    // payment, a move or a linked ability holds for the reference. A program
    // alone reads it, as it last was (rule 608.2h).
    if computed
        && matches!(
            object,
            ir::ObjectRef::Query { .. }
                | ir::ObjectRef::Result { .. }
                | ir::ObjectRef::Earlier { .. }
        )
        && let Some(held) = super::held_object_test::operand(lowering, scope, object)
    {
        return held.map(|held| {
            Input::Register(match held {
                super::references::Held::Object(object) => object,
                super::references::Held::Set(set) => super::object_refs::sole(scope, set),
            })
        });
    }
    let gap = if matches!(object, ir::ObjectRef::Affected) {
        // No predicate has an operand for the object that it changes.
        NodeCapability::Engine("each affected object as an operand")
    } else if !computed && matches!(object, ir::ObjectRef::AttachedTo(..)) {
        // A stored test reads the source and no permanent beside it.
        NodeCapability::Engine("attached permanent as an operand of a stored test")
    } else if matches!(object, ir::ObjectRef::Target { .. }) {
        NodeCapability::Engine(if computed {
            "one object of a group of targets"
        } else {
            "a stored test that compares with a chosen target"
        })
    } else if matches!(object, ir::ObjectRef::Query { .. }) {
        // A query can name a card as it last existed, which no card of the
        // zone is (rule 400.7). Only a capture of the new card would do.
        NodeCapability::Engine("card of a cost, a move or a linked exile as a filter operand")
    } else {
        NodeCapability::Engine(unnamed_operand(object))
    };
    Err(lowering.refuse("ObjectRef", object, gap))
}

/// A condition about the candidate itself. It lowers when one record of the
/// game answers it, or the negation of one.
fn candidate_condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    condition: &ir::Condition,
) -> Lowered<ObjectPredicate> {
    if let ir::Condition::Not(inner) = condition {
        let attached_damage = inputs.graveyard_exile_attached_damage;
        inputs.graveyard_exile_attached_damage = false;
        let inner = lowering.field("Not", |lowering| {
            candidate_condition(lowering, scope, inputs, filter, inner)
        });
        inputs.graveyard_exile_attached_damage = attached_damage;
        let inner = inner?;
        return Ok(ObjectPredicate::Not(Box::new(inner)));
    }
    let record = candidate_record(condition)
        .map_err(|gap| lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))?;
    Ok(match record {
        Record::Fact(fact) => ObjectPredicate::State(fact),
        // Rules 120.3 and 608.2h.
        Record::DamagedBy(source) => {
            if !inputs.reads.source {
                return lacks(lowering, filter, SOURCE_UNREAD);
            }
            let input =
                attached_damage::damage_source_input(lowering, scope, inputs, source, condition)?;
            ObjectPredicate::DamagedThisTurnBy(inputs.index(input))
        }
        Record::DamagedPlayer(player) => {
            ObjectPredicate::DamagedPlayerThisTurn(inputs.player(lowering, scope, player)?)
        }
        Record::Acted(acts) => attacks::acted(lowering, scope, inputs, filter, &acts)?,
        Record::CountersPut(puts) => puts.predicate(lowering, scope, inputs)?,
    })
}

/// The record that answers a condition about a candidate.
enum Record<'a> {
    Fact(ObjectStateFact),
    /// This object dealt damage to the candidate.
    DamagedBy(&'a ir::ObjectRef),
    /// The candidate dealt damage to this player.
    DamagedPlayer(&'a ir::PlayerRef),
    /// The candidate took one side of one of these acts.
    Acted(Vec<attacks::Act<'a>>),
    /// Counters were put on the candidate.
    CountersPut(super::counters_put::Puts<'a>),
}

/// Whether a predicate atom answers this condition about a candidate.
pub(super) fn a_record_answers(condition: &ir::Condition) -> bool {
    if let ir::Condition::Not(inner) = condition {
        return a_record_answers(inner);
    }
    candidate_record(condition).is_ok()
}

/// The record that states "the candidate did this, this turn", or the record
/// that the engine lacks.
fn candidate_record(condition: &ir::Condition) -> Result<Record<'_>, &'static str> {
    use ir::{EventSpec as E, ObjectEvent as O, ObjectFilter as F, ObjectRef as R};
    if super::turn_history::has_dealt_damage(condition) {
        return Ok(Record::Fact(ObjectStateFact::HasDealtDamage));
    }
    if let Some(puts) =
        super::counters_put::read(condition, |object| matches!(object, R::Candidate))
    {
        return Ok(Record::CountersPut(puts));
    }
    if let Some(event) = super::turn_history::history_at_least_one_combat(condition) {
        return history::combat_record(event);
    }
    let Some(event) = super::turn_history::history_at_least_one(condition) else {
        return Err("candidate condition other than an event of this turn");
    };
    let fact = match event {
        E::ZoneChange {
            from: None,
            to: ir::EventZone::Battlefield,
            objects: F::SameObject(R::Candidate),
        } => Ok(ObjectStateFact::EnteredThisTurn),
        // The permanent keeps no record of who controlled it as it entered.
        E::ZoneChange { .. } => Err("controller or origin of an entry this turn"),
        E::Object {
            event,
            objects: F::SameObject(R::Candidate),
        } => match event {
            O::Attacks => Ok(ObjectStateFact::AttackedThisTurn),
            // The mark of this turn also covers an attacker that became
            // blocked.
            O::Blocks => return Ok(acted(PairAct::Blocks, PairRole::Actor, None)),
            // The grammar also gives this event for "that blocked this
            // turn", which names the other side.
            O::BecomesBlocked => Err("blocked this turn read as becomes blocked"),
            O::TurnsFaceUp => Err("turned face up record of this turn"),
            O::LeavesBattlefield
            | O::AttacksAlone
            | O::AttacksAndIsNotBlocked
            | O::BecomesTapped
            | O::BecomesUntapped
            | O::Transforms
            | O::BecomesMonstrous
            | O::Mutates
            | O::Specializes
            | O::TappedForMana
            | O::LeavesGraveyard
            | O::Crewed
            | O::Explores
            | O::LeavesWithoutDying
            | O::PhasesIn
            | O::PhasesOut
            | O::Connives
            | O::Fights
            | O::BecomesRenowned
            | O::BecomesSaddled
            | O::Evolves
            | O::Devoured
            | O::Destroyed
            | O::Sacrificed
            | O::Trains
            | O::CumulativeUpkeepPaid
            | O::EchoPaid
            | O::TappedForTeamwork
            | O::FinalChapterResolves
            | O::FinalChapterTriggers
            | O::Countered
            | O::Plotted => Err("object event record of this turn"),
        },
        E::Object { .. } => Err("object event of another object"),
        E::Damage(damage) => return damage_record(damage),
        E::Pair {
            event,
            objects,
            others,
        } => return pair_record(*event, objects, others),
        E::Counters { .. } => Err("counters put on an object this turn"),
        E::Activated { .. }
        | E::Discard { .. }
        | E::Spell { .. }
        | E::Turn { .. }
        | E::State { .. }
        | E::AnyOf(..)
        | E::Filtered { .. }
        | E::SagaChapter(..)
        | E::Primitive { .. }
        | E::FirstEachTurn(..)
        | E::Player { .. }
        | E::NthEachTurn { .. }
        | E::BecomesTarget { .. }
        | E::Attack { .. }
        | E::Batch { .. }
        | E::ClassLevel { .. }
        | E::FirstForObjectEachTurn(..)
        | E::FirstEachGame(..)
        | E::Caused { .. }
        | E::ZoneChangeFromElsewhere { .. }
        | E::NthCounter { .. }
        | E::AttackUnblocked { .. }
        | E::AllAttack(..)
        | E::OntoStack(..)
        | E::Resolves(..)
        | E::CausesTrigger { .. }
        | E::ExploresCard { .. }
        | E::TappedForManaOf { .. }
        | E::ManaAdded { .. }
        | E::TargetsChosen { .. }
        | E::ControlChanges { .. }
        | E::CountersOnPlayer { .. }
        | E::AttacksWith { .. }
        | E::AttacksAsGroup { .. }
        | E::SpellTargeting { .. }
        | E::SpellOrActivation { .. }
        | E::PaysToActivate { .. }
        | E::ObjectBecomes(..)
        | E::WhileActivating { .. }
        | E::StateWithPlayer { .. }
        | E::WithOtherObject { .. }
        | E::OptionalCostUnpaid { .. } => Err("candidate history of another event"),
    };
    fact.map(Record::Fact)
}

fn acted(act: PairAct, role: PairRole, partner: Option<&ir::ObjectFilter>) -> Record<'_> {
    Record::Acted(vec![attacks::Act {
        kind: act,
        role,
        partner,
    }])
}

/// One object acting on another, where the candidate is one of the two.
fn pair_record<'a>(
    event: ir::PairEvent,
    objects: &'a ir::ObjectFilter,
    others: &'a ir::ObjectFilter,
) -> Result<Record<'a>, &'static str> {
    use ir::{ObjectFilter as F, ObjectRef as R, PairEvent as P};
    let candidate = |filter: &ir::ObjectFilter| matches!(filter, F::SameObject(R::Candidate));
    let (act, actor, object) = match event {
        P::Blocks => (PairAct::Blocks, objects, others),
        P::BecomesBlockedBy => (PairAct::Blocks, others, objects),
        P::Crews => (PairAct::Crews, objects, others),
        P::Saddles => (PairAct::Saddles, objects, others),
        P::BecomesAttachedTo
        | P::Exploits
        | P::Enlists
        | P::Mentors
        | P::BecomesUnattachedFrom
        | P::ChampionedWith
        | P::Stations
        | P::EntersAttachedTo
        | P::TransformsInto => return Err("record of a pair of objects this turn"),
    };
    if candidate(actor) {
        Ok(acted(act, PairRole::Actor, Some(object)))
    } else if candidate(object) {
        Ok(acted(act, PairRole::Object, Some(actor)))
    } else {
        Err("candidate history of another event")
    }
}

/// "Was dealt damage this turn", "dealt damage this turn", and the same with
/// one named source or recipient. Object pairs also distinguish combat
/// damage. These atoms do not add amounts.
fn damage_record(damage: &ir::DamageEvent) -> Result<Record<'_>, &'static str> {
    use ir::{DamageRecipients as To, ObjectFilter as F, ObjectRef as R};
    let ir::DamageEvent {
        source_kind,
        sources,
        recipients,
        kind,
        grouping,
        subject,
    } = damage;
    if !matches!(grouping, ir::DamageGrouping::SourceRecipient) {
        return Err("damage grouping");
    }
    if matches!(kind, ir::DamageKind::Combat)
        && matches!(subject, ir::DamageSubject::Source)
        && matches!(source_kind, ir::ObjectKind::Permanent)
        && matches!(sources, F::SameObject(R::Candidate))
        && let To::Objects(partner @ F::CardType(_)) = recipients
    {
        return Ok(acted(PairAct::CombatDamage, PairRole::Actor, Some(partner)));
    }
    if !matches!(kind, ir::DamageKind::Any) {
        return Err("combat, noncombat or excess damage record");
    }
    let unnamed = Err("damage between an object and a named source or recipient");
    let candidate_damaged = matches!(recipients, To::Objects(F::SameObject(R::Candidate)));
    if matches!(subject, ir::DamageSubject::Recipient) && candidate_damaged {
        if matches!(source_kind, ir::ObjectKind::Any) && matches!(sources, F::Any) {
            return Ok(Record::Fact(ObjectStateFact::WasDealtDamageThisTurn));
        }
        if let F::SameObject(source) = sources
            && !matches!(source, R::Candidate)
        {
            return Ok(Record::DamagedBy(source));
        }
        // The history of the acts keeps the sources that are permanents.
        if matches!(source_kind, ir::ObjectKind::Permanent)
            && !matches!(sources, F::Any | F::SameObject(_))
        {
            return Ok(acted(PairAct::Damages, PairRole::Object, Some(sources)));
        }
        return unnamed;
    }
    if matches!(subject, ir::DamageSubject::Source)
        && matches!(source_kind, ir::ObjectKind::Permanent)
        && matches!(sources, F::SameObject(R::Candidate))
    {
        if matches!(recipients, To::Any) {
            return Ok(Record::Fact(ObjectStateFact::DealtDamageThisTurn));
        }
        if let To::Players(ir::PlayerSet::One(player)) = recipients {
            return Ok(Record::DamagedPlayer(player));
        }
        if let To::Objects(recipients) = recipients {
            return Ok(acted(PairAct::Damages, PairRole::Actor, Some(recipients)));
        }
        return unnamed;
    }
    unnamed
}

/// A characteristic of the candidate, read where the filter is evaluated
/// (rules 202.3, 208 and 208.4b).
pub(super) fn property_number(
    lowering: &mut Lowering,
    property: &ir::Property,
) -> Lowered<vizier_rules::ObjectNumber> {
    use ir::Property;
    use vizier_rules::ObjectNumber;
    match property {
        Property::Power => Ok(ObjectNumber::Power),
        Property::Toughness => Ok(ObjectNumber::Toughness),
        Property::ManaValue => Ok(ObjectNumber::ManaValue),
        Property::ColorCount => Ok(ObjectNumber::ColorCount),
        Property::TotalPowerAndToughness => Ok(ObjectNumber::PowerPlusToughness),
        Property::BasePower => Ok(ObjectNumber::BasePower),
        Property::BaseToughness => Ok(ObjectNumber::BaseToughness),
        Property::SpellX
        | Property::Loyalty
        | Property::CreatureTypeCount
        | Property::CardTypeCount
        | Property::ColorSymbolCount
        | Property::ExiledCount
        | Property::CrewCount
        | Property::SubtypeCount
        | Property::SupertypeCount
        | Property::ToxicValue
        | Property::BushidoValue
        | Property::RegenerationsThisTurn
        | Property::GenericManaInCost
        | Property::ManaColorsCouldProduce
        | Property::CounterCount => Err(lowering.refuse(
            "Property",
            property,
            NodeCapability::Engine("a predicate that reads this number of an object"),
        )),
        // The record of a card holds what intensify added, and no object
        // predicate reads it with the printed starting number.
        Property::Intensity => Err(lowering.refuse(
            "Property",
            property,
            NodeCapability::Engine("intensity in an object filter"),
        )),
    }
}

/// The parity that a printed test asks for: 0 for even and 1 for odd.
fn printed_parity(comparison: &ir::Comparison, value: &ir::Expr) -> Option<i64> {
    let ir::Expr::Constant(value) = value else {
        return None;
    };
    match comparison {
        ir::Comparison::SameParity => Some(value.rem_euclid(2)),
        ir::Comparison::DifferentParity => Some(1 - value.rem_euclid(2)),
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::Less
        | ir::Comparison::LessOrEqual
        | ir::Comparison::Greater
        | ir::Comparison::GreaterOrEqual => None,
    }
}

/// A printed bound is the same at announcement and revalidation (rule
/// 608.2b). A computed bound needs a caller that performs the predicate.
fn numeric_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    reads: Reads,
    test: &ir::NumberTest,
) -> Lowered<(vizier_rules::IntegerComparison, Bound)> {
    let ir::NumberTest::Compare { comparison, value } = test else {
        return Err(lowering.refuse(
            "NumberTest",
            test,
            NodeCapability::Engine("comparison with a property of each object of a set"),
        ));
    };
    let op = fixed_comparison(lowering, comparison)?;
    let bound = filter_number::bound(lowering, scope, reads, test, value)?;
    Ok((op, bound))
}

pub(super) fn fixed_comparison(
    lowering: &mut Lowering,
    comparison: &ir::Comparison,
) -> Lowered<vizier_rules::IntegerComparison> {
    use vizier_rules::IntegerComparison;
    let op = match comparison {
        ir::Comparison::Equal => IntegerComparison::Equal,
        ir::Comparison::NotEqual => IntegerComparison::NotEqual,
        ir::Comparison::Less => IntegerComparison::LessThan,
        ir::Comparison::LessOrEqual => IntegerComparison::LessThanOrEqual,
        ir::Comparison::Greater => IntegerComparison::GreaterThan,
        ir::Comparison::GreaterOrEqual => IntegerComparison::GreaterThanOrEqual,
        ir::Comparison::SameParity | ir::Comparison::DifferentParity => {
            return Err(lowering.refuse(
                "Comparison",
                comparison,
                NodeCapability::Engine("object predicate for odd or even"),
            ));
        }
    };
    Ok(op)
}

/// "In your graveyard" or "in a graveyard": the cards are in that zone. A
/// card of a player's graveyard is owned by that player (rule 400.3), and
/// "a card you own in exile" names the owner, so a set of players is a test
/// of the owner beside the zone.
fn in_zone(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    zone: &ir::ZoneScope,
) -> Lowered<Option<ObjectPredicate>> {
    let (card_zone, owners) = match zone {
        ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => Ok((CardZone::YourGraveyard, None)),
        ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players,
        } => Ok((CardZone::AnyGraveyard, Some(players))),
        ir::ZoneScope::Players {
            zone: ir::EventZone::Exile,
            players,
        } if inputs.reads.exile => Ok((CardZone::Exile, Some(players))),
        ir::ZoneScope::Shared(ir::EventZone::Graveyard) => Ok((CardZone::AnyGraveyard, None)),
        ir::ZoneScope::Shared(ir::EventZone::Exile) if inputs.reads.exile => {
            Ok((CardZone::Exile, None))
        }
        ir::ZoneScope::Shared(..) | ir::ZoneScope::Players { .. } => Err(lowering.refuse(
            "ZoneScope",
            zone,
            NodeCapability::Engine("zone condition in a predicate of this reader"),
        )),
    }?;
    let read = match card_zone {
        CardZone::YourGraveyard | CardZone::AnyGraveyard => inputs.reads.zone,
        CardZone::Exile => inputs.reads.exile,
    };
    if !read || !inputs.conjunctive || inputs.zone.replace(card_zone).is_some() {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("zone condition in a predicate of this reader"),
        ));
    }
    owners.map_or(Ok(None), |players| {
        owned_by(lowering, scope, inputs, players)
    })
}

/// "Named N". A card in a graveyard can count as this name for the spells
/// of this name (Diligent Farmhand).
fn card_name(lowering: &mut Lowering, name: &str) -> ObjectPredicate {
    lowering.card_names.insert(name.to_owned());
    let hash = Box::new(vizier_content_magic::semantic_descriptor_hash(
        vizier_rules::SemanticNamespace::CardName,
        name,
    ));
    if lowering.spell_name.as_deref() == Some(name) {
        ObjectPredicate::Any(vec![
            ObjectPredicate::CardName(hash.clone()),
            ObjectPredicate::CountsAsNamed(hash),
        ])
    } else {
        ObjectPredicate::CardName(hash)
    }
}

/// "Controlled by" a player set. Every object on the battlefield has one
/// controller, so "other than" a player is the negation.
fn controlled_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    players: &ir::PlayerSet,
) -> Lowered<Option<ObjectPredicate>> {
    Ok(Some(match players {
        ir::PlayerSet::All => return Ok(None),
        ir::PlayerSet::One(ir::PlayerRef::Holder(ir::Designation::Monarch)) => {
            ObjectPredicate::ControlledByMonarch
        }
        ir::PlayerSet::One(player) => {
            ObjectPredicate::ControlledBy(inputs.player(lowering, scope, player)?)
        }
        ir::PlayerSet::OthersThan(player) => ObjectPredicate::Not(Box::new(
            ObjectPredicate::ControlledBy(inputs.player(lowering, scope, player)?),
        )),
        ir::PlayerSet::OpponentsOf(player) => {
            ObjectPredicate::ControlledByOpponentOf(inputs.player(lowering, scope, player)?)
        }
        // "Your team" is you and each player who is not your opponent (rules
        // 102.2 to 102.4).
        ir::PlayerSet::Matching { .. } if is_your_team(players) => {
            let you = inputs.player(lowering, scope, &ir::PlayerRef::AbilityController)?;
            ObjectPredicate::Not(Box::new(ObjectPredicate::ControlledByOpponentOf(you)))
        }
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            return Err(lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("object predicate for this set of controllers"),
            ));
        }
    }))
}

/// The players for whom "that player is on your team" holds.
pub(super) fn is_your_team(players: &ir::PlayerSet) -> bool {
    let ir::PlayerSet::Matching { binding, condition } = players else {
        return false;
    };
    let ir::Condition::SameTeam { player, other } = condition.as_ref() else {
        return false;
    };
    let member =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding.0);
    let you = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::AbilityController);
    member(player) && you(other) || you(player) && member(other)
}

/// "Owned by" a player set. Every object has one owner.
fn owned_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    players: &ir::PlayerSet,
) -> Lowered<Option<ObjectPredicate>> {
    Ok(Some(match players {
        ir::PlayerSet::All => return Ok(None),
        ir::PlayerSet::One(player) => {
            ObjectPredicate::OwnedBy(inputs.player(lowering, scope, player)?)
        }
        ir::PlayerSet::OthersThan(player) => ObjectPredicate::Not(Box::new(
            ObjectPredicate::OwnedBy(inputs.player(lowering, scope, player)?),
        )),
        // An opponent is not every other player (rules 102.2 and 102.3), so
        // the engine tests the relation itself.
        ir::PlayerSet::OpponentsOf(player) => {
            ObjectPredicate::OwnedByOpponentOf(inputs.player(lowering, scope, player)?)
        }
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            return Err(lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("object predicate for this set of owners"),
            ));
        }
    }))
}

/// A conjunction. A member every object satisfies drops out, and a nested
/// conjunction flattens into its parent.
fn all(members: impl IntoIterator<Item = Option<ObjectPredicate>>) -> Option<ObjectPredicate> {
    let mut flat = Vec::new();
    for member in members.into_iter().flatten() {
        if let ObjectPredicate::All(nested) = member {
            flat.extend(nested);
        } else {
            flat.push(member);
        }
    }
    match flat.len() {
        0 => None,
        1 => flat.pop(),
        _ => Some(ObjectPredicate::All(flat)),
    }
}

/// A disjunction. A member every object satisfies makes the whole
/// disjunction hold, and card type atoms merge into one mask.
fn any(members: Vec<Option<ObjectPredicate>>) -> Option<ObjectPredicate> {
    let mut flat = Vec::new();
    let mut mask = 0_u8;
    for member in members {
        match member? {
            ObjectPredicate::CardTypes(bits) => mask |= bits,
            ObjectPredicate::Any(nested) => flat.extend(nested),
            member @ (ObjectPredicate::All(_)
            | ObjectPredicate::Not(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::ControlledBy(_)
            | ObjectPredicate::ControlledByOpponentOf(_)
            | ObjectPredicate::ControlledByMonarch
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::Token
            | ObjectPredicate::Tapped
            | ObjectPredicate::Attacking
            | ObjectPredicate::Modified
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::Compare { .. }
            | ObjectPredicate::CompareInput { .. }
            | ObjectPredicate::ParityInput { .. }
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::State(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::CardProperty(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::HasCardTypeInput(_)
            | ObjectPredicate::AttachedTo(_)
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
            | ObjectPredicate::ManaSpentFrom { .. }
            | ObjectPredicate::TargetsPermanent(_)
            | ObjectPredicate::TargetsPlayer(_)
            | ObjectPredicate::OnStack(_)
            | ObjectPredicate::AbilityOf(_)
            | ObjectPredicate::CastFrom { .. }
            | ObjectPredicate::DamagedThisTurnBy(_)
            | ObjectPredicate::ConvokedSource(_)
            | ObjectPredicate::DamagedPlayerThisTurn(_)
            | ObjectPredicate::NonManaActivatedAbility
            | ObjectPredicate::HasBasicLandType
            | ObjectPredicate::BlockRelation { .. }
            | ObjectPredicate::Shares { .. }
            | ObjectPredicate::Blocking) => flat.push(member),
        }
    }
    if mask != 0 {
        flat.insert(0, ObjectPredicate::CardTypes(mask));
    }
    match flat.len() {
        1 => flat.pop(),
        _ => Some(ObjectPredicate::Any(flat)),
    }
}

#[cfg(test)]
mod banded_tests {
    use super::*;
    use crate::oracle_node::{CompilePath, bindings::Bindings};
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_rules::{ContributionKind, ProgramKind};

    fn battlefield(filter: ir::ObjectFilter) -> ir::ObjectSet {
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        }
    }

    #[test]
    fn banded_operand_requires_a_source_binding_and_preserves_conjuncts() {
        let filter = ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
            ir::ObjectFilter::Tapped,
        ]);
        let set = battlefield(filter);
        for bindings in [Bindings::with_source(), Bindings::with_departed_source()] {
            let mut scope = Scope {
                bindings,
                ..Scope::default()
            };
            assert!(
                banded_set(&mut Lowering::default(), &mut scope, &set)
                    .unwrap()
                    .is_ok()
            );
            let program = scope.emitter.finish(ProgramKind::TriggerResolution);
            assert!(program.operations.iter().any(|op| matches!(
                op,
                Operation::Select {
                    selector: SelectorKind::RelatedObjectsOfObject,
                    ..
                }
            )));
            assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::SelectMatching {
                predicate: ObjectPredicate::All(parts), ..
            } if parts.iter().any(|p| matches!(p, ObjectPredicate::CardTypes(_)))
                && parts.contains(&ObjectPredicate::Tapped)))
            );
        }
        assert!(
            banded_set(&mut Lowering::default(), &mut Scope::default(), &set)
                .unwrap()
                .is_err()
        );
        let wrong = battlefield(ir::ObjectFilter::BandedWith(ir::ObjectRef::EventSubject));
        assert!(
            banded_set(&mut Lowering::default(), &mut Scope::default(), &wrong)
                .unwrap()
                .is_err()
        );
        let duplicate = battlefield(ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
            ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
        ]));
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            banded_set(&mut Lowering::default(), &mut scope, &duplicate)
                .unwrap()
                .is_err()
        );
        let disjunction = battlefield(ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
            ir::ObjectFilter::Tapped,
        ]));
        assert!(banded_set(&mut Lowering::default(), &mut scope, &disjunction).is_none());
        let ir::ObjectSet::Zone { filter, .. } = &disjunction else {
            unreachable!()
        };
        assert!(lower_filter(&mut Lowering::default(), &mut scope, filter).is_err());
    }

    #[test]
    fn banded_attack_printed_card_emits_trigger_and_keyword_program() {
        let source = serde_json::from_str(r#"{"oracle_id":"8ddbe82b-7fc9-4b2c-85de-dc747adbb3ca","name":"Icatian Skirmishers","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Soldier","oracle_text":"First strike; banding (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nWhenever this creature attacks, all creatures banded with it gain first strike until end of turn.","keywords":["First strike","Banding"],"power":"1","toughness":"1"}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert!(ability.spec.effects.is_empty());
        assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
        assert!(
            ability
                .program
                .operations
                .windows(2)
                .any(|ops| matches!(ops, [
            Operation::ConstInt { out, value },
            Operation::Select { selector: SelectorKind::RelatedObjectsOfObject, inputs, .. }
        ] if *value == ObjectRelationKind::CombatBandmate.runtime_tag() && inputs[1] == *out))
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::SelectMatching {
                predicate: ObjectPredicate::CardTypes(_),
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { value, .. } if *value == crate::GrantedKeyword::FirstStrike.runtime_tag()
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(op,
            Operation::ForEach { operations, .. } if operations.iter().any(|inner| matches!(inner,
                Operation::ConstDuration { value: vizier_rules::DurationKind::UntilEndOfTurn, .. }
            ))
        )));
        assert_eq!(ability.continuous_programs.len(), 1);
        assert!(
            ability.continuous_programs[0]
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::GrantKeyword,
                        ..
                    }
                ))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn name_predicate_requires_a_registered_literal_and_a_selection() {
        let mut lowering = Lowering::default();
        let mut scope = Scope::default();
        let named = ir::ObjectFilter::Name("Known Name".to_owned());
        assert!(lower_filter(&mut lowering, &mut scope, &named).is_err());
        let reads = Reads {
            names: true,
            ..Reads::default()
        };
        for text in ["", " "] {
            let other = ir::ObjectFilter::Name(text.to_owned());
            assert!(lower_reading(&mut lowering, &mut scope, reads, &other).is_err());
        }
        let either = ir::ObjectFilter::AnyOf(vec![named, ir::ObjectFilter::Tapped]);
        let filter = lower_reading(&mut lowering, &mut scope, reads, &either).unwrap();
        assert!(matches!(filter.predicate, Some(ObjectPredicate::Any(terms))
            if matches!(terms.as_slice(), [ObjectPredicate::CardName(_), ObjectPredicate::Tapped])));
        assert!(
            super::super::objects::graveyard_filter(&mut lowering, &mut scope, &either).is_err()
        );
    }

    #[test]
    fn name_predicate_links_the_name_of_a_different_object() {
        let source = serde_json::from_str(r#"{"oracle_id":"0caeb396-e574-4e80-a1f6-79988fe9ba19","name":"Rufus Shinra","layout":"normal","mana_cost":"{1}{W}{B}","type_line":"Legendary Creature \u2014 Human Noble","oracle_text":"Whenever Rufus Shinra attacks, if you don't control a creature named Darkstar, create Darkstar, a legendary 2/2 white and black Dog creature token.","power":"2","toughness":"4"}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert_eq!(
            card.selection_names
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["Darkstar"]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(catalog.registries.card_names.id_for("Darkstar").is_some());
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn name_predicate_links_before_catalog_admission() {
        let source = serde_json::from_str(r#"{"oracle_id":"37e44e1c-481d-4f5d-b76b-036f40e9124e","name":"Flame Burst","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Flame Burst deals X damage to any target, where X is 2 plus the number of cards named Flame Burst in all graveyards."}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let mut card = card.unwrap();
        // Probe the linker directly. A name can occur in a predicate
        // without a corresponding definition or token in this catalog.
        let mut lowering = Lowering::default();
        let absent = ir::ObjectFilter::Name("Absent Witness".to_owned());
        let filter =
            super::super::objects::graveyard_filter(&mut lowering, &mut Scope::default(), &absent)
                .unwrap();
        let Some(ObjectPredicate::CardName(hash)) = filter.predicate else {
            panic!("expected a name identity");
        };
        card.selection_names.extend(lowering.card_names);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert_eq!(catalog.cards.len(), 1);
        let (_, name) = vizier_content_magic::card_name_by_semantic_hash(&catalog, *hash).unwrap();
        assert_eq!(name, "Absent Witness");
        let mut found = 0;
        for program in &mut catalog.programs {
            for operation in &mut program.operations {
                if let Operation::SelectMatching {
                    predicate: ObjectPredicate::Any(terms),
                    ..
                } = operation
                {
                    let [
                        ObjectPredicate::CardName(identity),
                        ObjectPredicate::CountsAsNamed(marked),
                    ] = terms.as_mut_slice()
                    else {
                        panic!("expected the name and its marker: {terms:?}");
                    };
                    assert_eq!(identity, marked);
                    assert_eq!(
                        **identity,
                        vizier_content_magic::semantic_descriptor_hash(
                            vizier_rules::SemanticNamespace::CardName,
                            "Flame Burst"
                        )
                    );
                    identity.0[0] ^= 1;
                    found += 1;
                }
            }
        }
        assert_eq!(found, 1);
        assert!(matches!(
            vizier_content_magic::validate_catalog(&catalog, &linked),
            Err(vizier_content_magic::ArtifactError::InvalidReference)
        ));
    }
}
/// Cast subscriptions read properties of the announced event spell, including
/// its mana value, whether it was kicked and whether its mana cost contains
/// X.
pub(super) fn cast_property(
    filter: &ir::ObjectFilter,
) -> Option<crate::TriggerObservationCondition> {
    use crate::TriggerObservationCondition;
    if matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Kicked)) {
        return Some(TriggerObservationCondition::SpellCardProperty(
            vizier_rules::CardProperty::WasKicked,
        ));
    }
    if matches!(filter, ir::ObjectFilter::State(ir::ObjectState::HasX)) {
        return Some(TriggerObservationCondition::SpellCardProperty(
            vizier_rules::CardProperty::ManaCostContainsX,
        ));
    }
    let ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = filter
    else {
        return None;
    };
    let value = u32::try_from(*value).ok()?;
    match comparison {
        ir::Comparison::SameParity if value <= 1 => {
            Some(TriggerObservationCondition::SpellManaValueParity { odd: value == 1 })
        }
        ir::Comparison::LessOrEqual => {
            Some(TriggerObservationCondition::SpellManaValueAtMost(value))
        }
        ir::Comparison::GreaterOrEqual => {
            Some(TriggerObservationCondition::SpellManaValueAtLeast(value))
        }
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::Less
        | ir::Comparison::Greater
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => None,
    }
}

/// A producer's basic land subtype, independent of its printed name.
pub(super) fn basic_land_type(filter: &ir::ObjectFilter) -> Option<crate::BasicLandType> {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let ir::ObjectFilter::Subtype(subtype) = filter else {
        return None;
    };
    if matches!(subtype, SubType::Plains) {
        Some(crate::BasicLandType::Plains)
    } else if matches!(subtype, SubType::Island) {
        Some(crate::BasicLandType::Island)
    } else if matches!(subtype, SubType::Swamp) {
        Some(crate::BasicLandType::Swamp)
    } else if matches!(subtype, SubType::Mountain) {
        Some(crate::BasicLandType::Mountain)
    } else if matches!(subtype, SubType::Forest) {
        Some(crate::BasicLandType::Forest)
    } else {
        None
    }
}

/// Subjects represented by the deployed battlefield zone restriction slots.
/// Every conjunct must be consumed; the runtime slots cannot carry exclusions.
#[derive(Clone, Copy)]
pub(super) enum ZoneReplacementSubject {
    InstantOrSorceryCards,
    ControlledEnchantedCreatures,
}

pub(super) fn zone_replacement_subject(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<ZoneReplacementSubject> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("no zone replacement slot for this subject"),
        ));
    };
    let mut creature = false;
    let mut enchanted = false;
    let mut controlled = false;
    let mut spell_types = false;
    let mut all_owners = false;
    let mut card = false;
    for part in parts {
        let flag = if matches!(part, ir::ObjectFilter::CardType(CardType::Creature)) {
            &mut creature
        } else if matches!(part, ir::ObjectFilter::State(ir::ObjectState::Enchanted)) {
            &mut enchanted
        } else if matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) {
            &mut controlled
        } else if let ir::ObjectFilter::AnyOf(types) = part {
            if types.len() != 2
                || !types
                    .iter()
                    .any(|t| matches!(t, ir::ObjectFilter::CardType(CardType::Instant)))
                || !types
                    .iter()
                    .any(|t| matches!(t, ir::ObjectFilter::CardType(CardType::Sorcery)))
            {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    part,
                    NodeCapability::Engine("no zone replacement slot for this subject"),
                ));
            }
            &mut spell_types
        } else if matches!(part, ir::ObjectFilter::OwnedBy(ir::PlayerSet::All)) {
            &mut all_owners
        } else if matches!(part, ir::ObjectFilter::IsCard) {
            &mut card
        } else {
            return Err(lowering.refuse(
                "ObjectFilter",
                part,
                NodeCapability::Engine("no zone replacement slot for this subject"),
            ));
        };
        if std::mem::replace(flag, true) {
            return Err(lowering.refuse(
                "ObjectFilter",
                part,
                NodeCapability::Engine("no zone replacement slot for this subject"),
            ));
        }
    }
    if creature && enchanted && controlled && !spell_types && !all_owners && !card {
        Ok(ZoneReplacementSubject::ControlledEnchantedCreatures)
    } else if spell_types && all_owners && card && !creature && !enchanted && !controlled {
        Ok(ZoneReplacementSubject::InstantOrSorceryCards)
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("no zone replacement slot for this subject"),
        ))
    }
}

#[cfg(test)]
mod attachment_identity_tests {
    use super::*;
    use vizier_rules::{Operation, ProgramKind, QueryKind};

    #[test]
    fn negated_attachment_identity_binds_the_host_object() {
        let host = ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source));
        let filter = ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(host)));
        let reads = Reads {
            source: true,
            ..Reads::default()
        };
        let mut scope = Scope {
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let lowered = lower_reading(&mut Lowering::default(), &mut scope, reads, &filter).unwrap();
        let Some(ObjectPredicate::Not(inner)) = lowered.predicate else {
            panic!("missing negation")
        };
        assert!(matches!(inner.as_ref(), ObjectPredicate::SameObject(0)));
        let [Input::Register(host)] = lowered.inputs.as_slice() else {
            panic!("missing host binding")
        };
        let host = *host;
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(op, Operation::Query { out, kind: QueryKind::AttachedObject, .. } if *out == host)));
        assert!(
            lower_reading(
                &mut Lowering::default(),
                &mut Scope::default(),
                reads,
                &filter
            )
            .is_err()
        );
        assert!(
            lower_reading(
                &mut Lowering::default(),
                &mut Scope::default(),
                Reads::default(),
                &filter
            )
            .is_err()
        );
    }
}
/// Predicate accepted by the deployed captured-toughness selection.
pub(super) fn opponents_creatures_below_exploited(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 3
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::Property { property: ir::Property::Toughness, test } if super::values::less_than_exploited_toughness(test)))
}

/// The deployed tap procedure selects untapped basic-typed permanents
/// controlled by the player whose step triggered the ability.
pub(super) fn untapped_event_player_basic_lands(
    objects: &ir::ObjectSet,
) -> Option<crate::BasicLandType> {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::SubType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: F::AllOf(filters),
    } = objects
    else {
        return None;
    };
    if filters.len() != 3
        || !filters.iter().any(|f| {
            matches!(
                f,
                F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
            )
        })
        || !filters
            .iter()
            .any(|f| matches!(f, F::Not(inner) if matches!(inner.as_ref(), F::Tapped)))
    {
        return None;
    }
    filters.iter().find_map(|filter| {
        if let F::Subtype(subtype) = filter {
            if matches!(subtype, SubType::Plains) {
                Some(crate::BasicLandType::Plains)
            } else if matches!(subtype, SubType::Island) {
                Some(crate::BasicLandType::Island)
            } else if matches!(subtype, SubType::Swamp) {
                Some(crate::BasicLandType::Swamp)
            } else if matches!(subtype, SubType::Mountain) {
                Some(crate::BasicLandType::Mountain)
            } else if matches!(subtype, SubType::Forest) {
                Some(crate::BasicLandType::Forest)
            } else {
                None
            }
        } else {
            None
        }
    })
}

/// A battlefield creature that the departed Aura could legally enchant.
pub(super) fn enchantable_creature(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    if let F::AllOf(parts) = filter {
        matches!(parts.as_slice(),
            [F::CardType(CardType::Creature), F::CouldBeEnchantedBy(aura)]
            | [F::CouldBeEnchantedBy(aura), F::CardType(CardType::Creature)]
            if super::aura_return::aura_after_host(aura))
    } else {
        false
    }
}
