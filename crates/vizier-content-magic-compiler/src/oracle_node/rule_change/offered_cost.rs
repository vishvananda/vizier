//! Owner of `SpellCostModifier::Alternate` and `AlternateDuring` of a static
//! ability that names the controller's spells: an alternative cost that the
//! permanent offers (rules 118.9 and 601.2b). The price is mana or nothing.
//! The limit is none or once each turn, the turns are every turn or the
//! controller's, and the filter may name the hand or exile as the zone that
//! the spell is cast from. Every other operand is refused.
//!
//! Work: one visit of each part of the filter and of the cost.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{OfferedFrom, SpellCostPayer};
use vizier_rules::{
    Capability, EntryTerm, GrantMana, Operation, Program, ProgramKind, RestrictionKind,
};

use crate::oracle_node::bindings::{Bindings, Scope, SourceBinding};
use crate::oracle_node::context::{AbilityOrigin, Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{chosen_filter, filter, play_terms, vocabulary};

fn gap(lowering: &mut Lowering, modifier: &ir::SpellCostModifier, name: &'static str) -> Refused {
    lowering.refuse("SpellCostModifier", modifier, NodeCapability::Engine(name))
}

/// Whether the modifier states an offered cost that this module reads. A
/// keyword cost, such as collect evidence, has its own reader.
pub(super) fn states_offer(modifier: &ir::SpellCostModifier) -> bool {
    let cost = match modifier {
        ir::SpellCostModifier::Alternate { cost, .. }
        | ir::SpellCostModifier::AlternateDuring { cost, .. } => cost,
        ir::SpellCostModifier::Increase(_)
        | ir::SpellCostModifier::Reduce { .. }
        | ir::SpellCostModifier::Minimum(_)
        | ir::SpellCostModifier::PayToReduce { .. }
        | ir::SpellCostModifier::Scaled { .. }
        | ir::SpellCostModifier::OptionalAdditional { .. } => return false,
    };
    match cost {
        ir::PlayCost::Alternate(ir::Operand::Cost(cost)) => !cost
            .parts
            .iter()
            .any(|part| matches!(part, ir::CostPart::Keyword { .. })),
        ir::PlayCost::Alternate(_)
        | ir::PlayCost::Free
        | ir::PlayCost::Normal
        | ir::PlayCost::Additional(_)
        | ir::PlayCost::Using(_)
        | ir::PlayCost::Reduced(_) => true,
    }
}

/// Generic, white, blue, black, red, green and colorless mana.
type Price = [u32; 7];

fn add_symbol(price: &mut Price, symbol: &ir::ManaSymbol) -> Option<()> {
    let (place, amount) = match symbol {
        ir::ManaSymbol::Generic(amount) => (0, *amount),
        ir::ManaSymbol::Color(color) => (
            match color {
                ir::ManaColor::White => 1,
                ir::ManaColor::Blue => 2,
                ir::ManaColor::Black => 3,
                ir::ManaColor::Red => 4,
                ir::ManaColor::Green => 5,
                ir::ManaColor::Colorless => 6,
                ir::ManaColor::Chosen => return None,
            },
            1,
        ),
        ir::ManaSymbol::Snow
        | ir::ManaSymbol::X
        | ir::ManaSymbol::Hybrid(..)
        | ir::ManaSymbol::Phyrexian(_)
        | ir::ManaSymbol::MonocoloredHybrid(_)
        | ir::ManaSymbol::Rainbow => return None,
    };
    let held = price.get_mut(place)?;
    *held = held.checked_add(amount)?;
    Some(())
}

/// The mana of the cost, or the engine gap of what else it asks.
fn price(cost: &ir::PlayCost) -> Result<Price, &'static str> {
    const COMPONENT: &str = "component of an offered cost other than mana";
    let mut price = [0_u32; 7];
    let operand = match cost {
        ir::PlayCost::Free => return Ok(price),
        ir::PlayCost::Alternate(operand) => operand,
        ir::PlayCost::Normal
        | ir::PlayCost::Additional(_)
        | ir::PlayCost::Using(_)
        | ir::PlayCost::Reduced(_) => return Err("offered cost of this kind"),
    };
    if let ir::Operand::Cost(cost) = operand {
        for part in &cost.parts {
            let ir::CostPart::Mana(symbols) = part else {
                return Err(COMPONENT);
            };
            for symbol in symbols {
                add_symbol(&mut price, symbol).ok_or(COMPONENT)?;
            }
        }
        return Ok(price);
    }
    let ir::Operand::List(members) = operand else {
        return Err(COMPONENT);
    };
    for member in members {
        let amount = vocabulary::generic_mana_operand(member).ok_or(COMPONENT)?;
        price[0] = price[0].checked_add(amount).ok_or(COMPONENT)?;
    }
    Ok(price)
}

fn once_each_turn(limit: Option<&ir::PlayLimit>) -> Result<bool, &'static str> {
    match limit {
        None => Ok(false),
        Some(ir::PlayLimit::EachTurn(1)) => Ok(true),
        Some(
            ir::PlayLimit::EachTurn(_)
            | ir::PlayLimit::Total(_)
            | ir::PlayLimit::OnePerCardType(_)
            | ir::PlayLimit::OnePerColorEachTurn,
        ) => Err("use limit of an offered cost"),
    }
}

/// The zone that a part of the filter names, when it names one this offer can
/// require.
fn zone_part(filter: &ir::ObjectFilter) -> Option<OfferedFrom> {
    let ir::ObjectFilter::InZone(scope) = filter else {
        return None;
    };
    let (zone, players) = match scope {
        ir::ZoneScope::Shared(zone) => (zone, None),
        ir::ZoneScope::Players { zone, players } => (zone, Some(players)),
    };
    if players.is_some_and(|players| {
        !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    }) {
        return None;
    }
    if matches!(zone, ir::EventZone::Hand) {
        Some(OfferedFrom::Hand)
    } else if matches!(zone, ir::EventZone::Exile) {
        Some(OfferedFrom::Exile)
    } else {
        None
    }
}

/// The zone that the spells must be cast from, and the rest of the filter.
fn zone_of(spells: &ir::ObjectFilter) -> (OfferedFrom, Vec<&ir::ObjectFilter>) {
    let parts = if let ir::ObjectFilter::AllOf(members) = spells {
        members.iter().gather()
    } else {
        vec![spells]
    };
    let mut from = OfferedFrom::Any;
    let mut rest = Vec::new();
    for part in parts {
        match zone_part(part) {
            Some(zone) if from == OfferedFrom::Any => from = zone,
            Some(_) | None => {
                if !matches!(part, ir::ObjectFilter::Any) {
                    rest.push(part);
                }
            }
        }
    }
    (from, rest)
}

/// The mana that a permission asks instead of the mana cost (rule 118.9), and
/// the other parts of that cost.
pub(in crate::oracle_node) fn permission_price(
    cost: &ir::Cost,
) -> Option<([u8; 7], Vec<ir::CostPart>)> {
    let mut price = [0_u32; 7];
    let mut others = Vec::new();
    for part in &cost.parts {
        if let ir::CostPart::Mana(symbols) = part {
            for symbol in symbols {
                add_symbol(&mut price, symbol)?;
            }
        } else {
            others.push(part.clone());
        }
    }
    let mut mana = [0_u8; 7];
    for (unit, amount) in mana.iter_mut().zip(price) {
        *unit = u8::try_from(amount).ok()?;
    }
    Some((mana, others))
}

/// The two instructions of an offer after its operands are lowered.
fn finish(
    scope: &mut Scope,
    predicate: Option<vizier_rules::ObjectPredicate>,
    inputs: Vec<vizier_rules::Register>,
    price: Price,
    from: OfferedFrom,
    once: bool,
    own_turn: bool,
) -> Program {
    scope.emitter.require(Capability::CostCalculation);
    scope.emitter.push(Operation::EmitSpellCostAdjustment {
        payer: SpellCostPayer::SourceController,
        predicate,
        inputs,
        amount: 1,
        increase: false,
    });
    let operands = price
        .into_iter()
        .map(i64::from)
        .chain([from.operand(), i64::from(once), i64::from(own_turn)])
        .map(|value| scope.emitter.constant(value))
        .gather();
    scope.emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::SpellCostOffer,
        inputs: operands,
    });
    std::mem::take(&mut scope.emitter).finish(ProgramKind::ContinuousContribution)
}

/// Lower one offered cost of the ability controller's spells.
pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
) -> Lowered<Program> {
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return Err(gap(lowering, modifier, "offered cost of another player"));
    }
    // Only the permanents' abilities are read for offers.
    if lowering.origin == AbilityOrigin::Emblem
        || !matches!(
            lowering.zones.as_deref(),
            None | Some([crate::AbilityZone::Battlefield])
        )
    {
        return Err(gap(
            lowering,
            modifier,
            "offered cost of an ability outside the battlefield",
        ));
    }
    let (cost, limit, own_turn) = match modifier {
        ir::SpellCostModifier::Alternate { cost, limit } => (cost, limit.as_ref(), false),
        ir::SpellCostModifier::AlternateDuring {
            cost,
            limit,
            during,
        } => {
            if !matches!(
                during,
                ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)
            ) {
                return Err(gap(
                    lowering,
                    modifier,
                    "offered cost during another player's turn",
                ));
            }
            (cost, limit.as_ref(), true)
        }
        ir::SpellCostModifier::Increase(_)
        | ir::SpellCostModifier::Reduce { .. }
        | ir::SpellCostModifier::Minimum(_)
        | ir::SpellCostModifier::PayToReduce { .. }
        | ir::SpellCostModifier::Scaled { .. }
        | ir::SpellCostModifier::OptionalAdditional { .. } => {
            return Err(gap(lowering, modifier, "offered cost of this kind"));
        }
    };
    let price = price(cost).map_err(|name| gap(lowering, modifier, name))?;
    if price.iter().any(|amount| *amount > u32::from(u8::MAX)) {
        return Err(gap(lowering, modifier, "offered cost of this much mana"));
    }
    let once = once_each_turn(limit).map_err(|name| gap(lowering, modifier, name))?;
    let (from, parts) = zone_of(spells);
    let (mut scope, predicate, inputs) = spells_predicate(lowering, spells, parts)?;
    Ok(finish(
        &mut scope, predicate, inputs, price, from, once, own_turn,
    ))
}

type Spells = (
    Scope,
    Option<vizier_rules::ObjectPredicate>,
    Vec<vizier_rules::Register>,
);

/// The test of the spells that the offer names, from the parts of the filter
/// that are not its zone.
fn spells_predicate(
    lowering: &mut Lowering,
    spells: &ir::ObjectFilter,
    parts: Vec<&ir::ObjectFilter>,
) -> Lowered<Spells> {
    let mut scope = Scope::default();
    scope.bindings.source = SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        card_subtypes: true,
        stack: true,
        caster_is_controller: true,
        ..filter::Reads::default()
    };
    let described = match parts.as_slice() {
        [] => None,
        [only] => Some((*only).clone()),
        _ => Some(ir::ObjectFilter::AllOf(parts.into_iter().cloned().gather())),
    };
    let mut lowered = match &described {
        None => None,
        Some(described) => Some(lowering.field("spells", |lowering| {
            filter::lower_reading(
                lowering,
                &mut scope,
                filter::Reads {
                    rule_bounds: true,
                    ..reads
                },
                described,
            )
        })?),
    };
    // A computed number is read by the offer's own program, before the words,
    // from the source and its controller.
    let computed = lowered.as_ref().is_some_and(|lowered| {
        lowered
            .inputs
            .iter()
            .any(|input| matches!(input, filter::Input::Counted(_)))
    });
    if computed && let Some(described) = &described {
        scope = Scope::default();
        scope.emitter.read_only();
        scope.bindings = Bindings::with_source();
        scope.source_object();
        scope.controller();
        lowered = Some(lowering.field("spells", |lowering| {
            filter::lower_reading(
                lowering,
                &mut scope,
                filter::Reads {
                    computed: true,
                    ..reads
                },
                described,
            )
        })?);
    }
    let (predicate, inputs) = match lowered {
        None => (None, Vec::new()),
        Some(lowered) => (lowered.predicate, lowered.inputs),
    };
    // The computed number is one input, after the words.
    let words = inputs.len().saturating_sub(usize::from(computed));
    let readable = chosen_filter::static_inputs(&inputs[..words])
        && inputs[..words]
            .iter()
            .all(|input| matches!(input, filter::Input::Subtype(_)))
        && inputs[words..]
            .iter()
            .all(|input| matches!(input, filter::Input::Register(_)))
        && predicate.as_ref().is_none_or(|predicate| {
            vizier_content_magic::offered_predicate_is_supported(
                predicate,
                computed.then_some(words),
            )
        });
    if !readable {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("filter of the spells of an offered cost"),
        ));
    }
    let inputs = filter::registers(lowering, &mut scope, inputs)?;
    Ok((scope, predicate, inputs))
}

/// "You may cast spells from your hand without paying their mana costs": a
/// permission over the hand that changes the cost is an alternative cost of
/// the spells there (rules 118.9 and 601.2b). The filters are those of the
/// set of cards and of the permission.
pub(in crate::oracle_node) fn hand_permission(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    filters: [&ir::ObjectFilter; 2],
    read: &play_terms::Read<'_>,
) -> Lowered<Program> {
    if read.added.is_some()
        || read.entry_spells.is_some()
        || read.terms.entry != EntryTerm::None
        || read.terms.mana != GrantMana::Normal
        || read.terms.exiles
    {
        return Err(refuse_hand(
            lowering,
            rule,
            "terms of a permission over the hand other than its cost",
        ));
    }
    if lowering.origin == AbilityOrigin::Emblem
        || !matches!(
            lowering.zones.as_deref(),
            None | Some([crate::AbilityZone::Battlefield])
        )
    {
        return Err(refuse_hand(
            lowering,
            rule,
            "offered cost of an ability outside the battlefield",
        ));
    }
    let cost = match (read.terms.free, read.alternate) {
        (true, None) => ir::PlayCost::Free,
        (false, Some(cost)) => ir::PlayCost::Alternate(cost.clone()),
        (true, Some(_)) | (false, None) => {
            return Err(refuse_hand(
                lowering,
                rule,
                "permission over the hand that changes no cost",
            ));
        }
    };
    let price = price(&cost).map_err(|name| refuse_hand(lowering, rule, name))?;
    if price.iter().any(|amount| *amount > u32::from(u8::MAX)) {
        return Err(refuse_hand(
            lowering,
            rule,
            "offered cost of this much mana",
        ));
    }
    let once = once_each_turn(read.limit).map_err(|name| refuse_hand(lowering, rule, name))?;
    let own_turn = match read.during {
        None => false,
        Some(ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)) => {
            true
        }
        Some(_) => return Err(refuse_hand(lowering, rule, play_terms::TURNS)),
    };
    let described = ir::ObjectFilter::AllOf(
        filters
            .into_iter()
            .chain(read.cast_filter)
            .cloned()
            .gather(),
    );
    let (from, parts) = zone_of(&described);
    if from == OfferedFrom::Exile {
        return Err(refuse_hand(
            lowering,
            rule,
            "permission of this kind over the hand",
        ));
    }
    let (mut scope, predicate, inputs) = spells_predicate(lowering, &described, parts)?;
    Ok(finish(
        &mut scope,
        predicate,
        inputs,
        price,
        OfferedFrom::Hand,
        once,
        own_turn,
    ))
}

fn refuse_hand(lowering: &mut Lowering, rule: &ir::PlayerRule, name: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(name))
}
