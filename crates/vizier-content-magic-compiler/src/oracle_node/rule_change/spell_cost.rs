//! Owner of `ir::SpellCostModifier` under a player's `SpellCost` rule: what
//! casting a spell costs (rule 601.2f).
//!
//! The filters that have their own restriction keep it, so that their
//! program hashes do not change. Every other constant generic adjustment is
//! one `EmitSpellCostAdjustment` over the shared object predicate.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{ColoredCostReduction, ManaColor, SpellCostPayer};
use vizier_rules::{Capability, Operation, Program, ProgramKind, RestrictionKind, ValueType};

use super::offered_cost;
use crate::oracle_node::bindings::{Scope, SourceBinding};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::emit::Emitter;
use crate::oracle_node::frame::NodeAbility;
use crate::oracle_node::group::{self, GroupKind, NodeGroup, PartRole};
use crate::oracle_node::{
    activation_cost, casting, chosen_filter, filter, library_access, vocabulary,
};

fn refuse(lowering: &mut Lowering, modifier: &ir::SpellCostModifier) -> Refused {
    lowering.refuse(
        "SpellCostModifier",
        modifier,
        NodeCapability::Engine(missing(modifier)),
    )
}

/// What the cost programs lack for a modifier that none of them states.
fn missing(modifier: &ir::SpellCostModifier) -> &'static str {
    use ir::SpellCostModifier as M;
    match modifier {
        M::Increase(..) => "no cost program states this increase of a spell cost",
        M::Reduce { .. } => "no cost program states this reduction of a spell cost",
        M::Alternate { .. } | M::AlternateDuring { .. } => {
            "no static offers a spell an alternative cost"
        }
        M::Minimum(..) => "no least total cost of a spell",
        M::PayToReduce { .. } => "no static offers a payment that reduces a spell cost",
        M::Scaled { .. } => "no multiplied spell cost",
        M::OptionalAdditional { .. } => "no static offers a spell an optional additional cost",
    }
}

fn subtype_discount(spells: &ir::ObjectFilter, amount: u32) -> Option<Program> {
    use ir::ObjectFilter;
    let (filters, kind) = if matches!(spells, ObjectFilter::Subtype(..)) {
        (
            std::slice::from_ref(spells),
            RestrictionKind::SpellCostReductionForSubtype,
        )
    } else if let ObjectFilter::AnyOf(types) = spells
        && types.len() == 2
    {
        (
            types.as_slice(),
            RestrictionKind::SpellCostReductionForEitherSubtype,
        )
    } else {
        return None;
    };
    subtype_cost_program(filters, kind, amount)
}

pub(in crate::oracle_node) fn controlled_subtype_discount(
    filter: &ir::ObjectFilter,
    amount: u32,
) -> Option<Program> {
    subtype_cost_program(
        std::slice::from_ref(filter),
        RestrictionKind::SelfSpellCostReductionIfControlsSubtype,
        amount,
    )
}

fn subtype_cost_program(
    filters: &[ir::ObjectFilter],
    kind: RestrictionKind,
    amount: u32,
) -> Option<Program> {
    let mut emitter = Emitter::default();
    emitter.require(Capability::CostCalculation);
    let mut inputs = Vec::new();
    let mut previous = None;
    for filter in filters {
        let ir::ObjectFilter::Subtype(subtype) = filter else {
            return None;
        };
        let name = if kind == RestrictionKind::SelfSpellCostReductionIfControlsSubtype {
            vocabulary::permanent_subtype_name(subtype)?
        } else {
            vocabulary::spell_subtype_name(subtype)?
        };
        if previous == Some(name) || vizier_content_magic::is_land_subtype(name) {
            return None;
        }
        previous = Some(name);
        let out = emitter.register(ValueType::Subtype);
        emitter.push(Operation::ConstSubtype {
            out,
            value: name.to_owned(),
        });
        inputs.push(out);
    }
    inputs.push(emitter.constant(i64::from(amount)));
    emitter.push(Operation::EmitRestriction { kind, inputs });
    Some(emitter.finish(ProgramKind::ContinuousContribution))
}

/// CR 601.2f. Keep a disjunction in a single cost contribution so that a
/// multicolored or multi-type spell never receives the same discount twice.
fn spell_filter(filter: &ir::ObjectFilter) -> Option<(u8, i64)> {
    use ir::ObjectFilter;
    fn color_bits(filter: &ObjectFilter) -> Option<i64> {
        if matches!(filter, ObjectFilter::Colorless) {
            return Some(0);
        }
        let filters = if let ObjectFilter::AnyOf(options) = filter {
            options.as_slice()
        } else {
            std::slice::from_ref(filter)
        };
        let colors = vocabulary::color_alternatives(filters)?;
        Some(
            colors
                .into_iter()
                .fold(0, |bits, color| bits | i64::from(color.runtime_bit())),
        )
    }
    if let ObjectFilter::AllOf(terms) = filter {
        let [left, right] = terms.as_slice() else {
            return None;
        };
        let (types, color) = if let Some(types) = vocabulary::type_mask(left) {
            (types, right)
        } else {
            (vocabulary::type_mask(right)?, left)
        };
        return Some((types, color_bits(color)?));
    }
    if let Some(types) = vocabulary::type_mask(filter) {
        return Some((types, -1));
    }
    Some((0, color_bits(filter)?))
}

/// The reductions that have their own restriction. Each has a fixed caster
/// scope, so use one only when the scope and the filter both match.
fn fixed_reduction(
    lowering: &Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    spill_into_generic: bool,
    amount: u32,
) -> Option<Program> {
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let everyone = matches!(players, ir::PlayerSet::All);
    let kind = if controller && matches!(spells, ir::ObjectFilter::Any) {
        RestrictionKind::SpellCostReduction
    } else if controller
        && matches!(spells, ir::ObjectFilter::AnyOf(types) if matches!(types.as_slice(),
        [ir::ObjectFilter::CardType(CardType::Instant), ir::ObjectFilter::CardType(CardType::Sorcery)]
        | [ir::ObjectFilter::CardType(CardType::Sorcery), ir::ObjectFilter::CardType(CardType::Instant)]))
    {
        RestrictionKind::InstantSorcerySpellCostReduction
    } else if everyone
        && matches!(
            spells,
            ir::ObjectFilter::TargetsAny(recipients) if matches!(recipients.as_ref(), ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)))
        )
    {
        RestrictionKind::SpellCostReductionWhenTargetingSource
    } else if controller
        && spill_into_generic
        && matches!(spells, ir::ObjectFilter::Chosen(ir::ValueKind::CardType))
        && lowering.single_entry_value() == Some(crate::EntryValueKind::CardType)
    {
        RestrictionKind::SpellCostReductionForChosenCardType
    } else if controller && let Some((card_types, colors)) = spell_filter(spells) {
        return Some(crate::compiler_effects::constant_restriction_program(
            vec![i64::from(card_types), colors, i64::from(amount)],
            RestrictionKind::SpellCostReductionForCharacteristics,
        ));
    } else if controller {
        return subtype_discount(spells, amount);
    } else {
        return None;
    };
    Some(crate::compiler_effects::constant_restriction_program(
        vec![i64::from(amount)],
        kind,
    ))
}

/// The players that a cost rule can name, relative to its source.
pub(in crate::oracle_node) fn caster(players: &ir::PlayerSet) -> Option<SpellCostPayer> {
    match players {
        ir::PlayerSet::All => Some(SpellCostPayer::Any),
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
            Some(SpellCostPayer::SourceController)
        }
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => {
            Some(SpellCostPayer::Opponent)
        }
        ir::PlayerSet::OthersThan(ir::PlayerRef::Active) => Some(SpellCostPayer::Nonactive),
        ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(object))
            if matches!(object.as_ref(), ir::ObjectRef::Source) =>
        {
            Some(SpellCostPayer::SourceAttachedPlayer)
        }
        ir::PlayerSet::One(..)
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::DamageRecipients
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
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => None,
    }
}

/// The mana that one adjustment moves: its generic units and, for a
/// reduction, its colored units.
#[derive(Clone, Copy)]
pub(in crate::oracle_node) struct Units {
    pub(in crate::oracle_node) generic: u32,
    pub(in crate::oracle_node) colored: Option<ColoredCostReduction>,
    /// The life that the caster may pay to take the colored unit. `None` is a
    /// change that applies with no choice.
    pub(in crate::oracle_node) life: Option<u32>,
}

impl Units {
    const fn generic(generic: u32) -> Self {
        Self {
            generic,
            colored: None,
            life: None,
        }
    }
}

/// "You may pay N life. Those spells cost {C} less to cast if you paid life
/// this way" (rules 118.8 and 601.2f). The reduction takes one colored symbol
/// and no generic mana.
fn life_for_color(cost: &ir::Operand, mana: &ir::Operand) -> Option<Units> {
    let ir::Operand::Cost(cost) = cost else {
        return None;
    };
    let [ir::CostPart::Life(ir::Expr::Constant(life))] = cost.parts.as_slice() else {
        return None;
    };
    let ir::Operand::List(symbols) = mana else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = symbols.as_slice()
    else {
        return None;
    };
    if family != "ManaSymbol" || !operands.is_empty() {
        return None;
    }
    let mut units = [0_u8; 5];
    let place = [
        "ManaCostW",
        "ManaCostU",
        "ManaCostB",
        "ManaCostR",
        "ManaCostG",
    ]
    .iter()
    .position(|name| name == form)?;
    *units.get_mut(place)? = 1;
    Some(Units {
        generic: 0,
        colored: Some(ColoredCostReduction {
            units,
            spills_into_generic: false,
        }),
        life: Some(u32::try_from(*life).ok().filter(|life| *life > 0)?),
    })
}

/// "... cost an additional N life to cast" (rules 118.8 and 601.2f).
fn additional_life(cost: &ir::Cost) -> Option<u32> {
    let [ir::CostPart::Life(ir::Expr::Constant(life))] = cost.parts.as_slice() else {
        return None;
    };
    u32::try_from(*life).ok().filter(|life| *life > 0)
}

/// The units of a constant reduction (rules 118.7b and 118.7c). A counted or
/// variable amount and a reduction of colorless mana are refused.
pub(in crate::oracle_node) fn reduction_units(
    lowering: &mut Lowering,
    reductions: &[ir::ManaReduction],
    spills_into_generic: bool,
) -> Lowered<Option<Units>> {
    let mut generic = 0_u32;
    let mut colored = [0_u8; 5];
    for reduction in reductions {
        let ir::Expr::Constant(amount) = &reduction.amount else {
            return Ok(None);
        };
        let Some(amount) = u8::try_from(*amount).ok().filter(|amount| *amount > 0) else {
            return Ok(None);
        };
        let Some(color) = &reduction.color else {
            generic += u32::from(amount);
            continue;
        };
        let Some(color) = vocabulary::color(lowering, color)? else {
            return Ok(None);
        };
        let place = match color {
            ManaColor::White => 0,
            ManaColor::Blue => 1,
            ManaColor::Black => 2,
            ManaColor::Red => 3,
            ManaColor::Green => 4,
            ManaColor::Colorless => return Ok(None),
        };
        let Some(total) = colored[place].checked_add(amount) else {
            return Ok(None);
        };
        colored[place] = total;
    }
    let colored = (colored != [0; 5]).then_some(ColoredCostReduction {
        units: colored,
        spills_into_generic,
    });
    Ok((generic > 0 || colored.is_some()).then_some(Units {
        generic,
        colored,
        life: None,
    }))
}

/// A constant adjustment of the spells a filter accepts. The filter owner
/// lowers the filter; only atoms that read the spell are admitted.
/// The inputs of a rule's filter: the subtype words, then what the rule's
/// permanent binds, its source and its controller.
pub(in crate::oracle_node) fn rule_inputs(inputs: &[filter::Input]) -> bool {
    let words = inputs
        .iter()
        .take_while(|input| matches!(input, filter::Input::Subtype(_)))
        .count();
    let (words, bound) = inputs.split_at(words);
    chosen_filter::static_inputs(words)
        && matches!(
            bound,
            [] | [filter::Input::Source | filter::Input::Controller]
                | [filter::Input::Source, filter::Input::Controller]
                | [filter::Input::Controller, filter::Input::Source]
        )
}

fn filtered_adjustment(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
    units: Units,
    increase: bool,
    count: Option<u16>,
) -> Lowered<Program> {
    let Some(payer) = caster(players) else {
        return Err(refuse(lowering, modifier));
    };
    // Cost modifiers are read from permanents (rule 611.3), or from a card
    // with an eminence-style rule in the command zone or on the battlefield.
    let command_and_battlefield = matches!(
        lowering.zones.as_deref(),
        Some(
            [crate::AbilityZone::Command, crate::AbilityZone::Battlefield]
                | [crate::AbilityZone::Battlefield, crate::AbilityZone::Command]
        )
    ) && count.is_none();
    // A spell states a rule about itself while it is on the stack (rule
    // 113.6b).
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield | crate::AbilityZone::Stack])
    ) && !command_and_battlefield
    {
        return Err(refuse(lowering, modifier));
    }
    // From the stack, the engine reads only "spells that target it".
    if matches!(lowering.zones.as_deref(), Some([crate::AbilityZone::Stack]))
        && !matches!(
            spells,
            ir::ObjectFilter::TargetsAny(recipients) if matches!(
                recipients.as_ref(),
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            )
        )
    {
        return Err(refuse(lowering, modifier));
    }
    // The rule's permanent supplies the entry choice that a filter names.
    let mut scope = Scope::default();
    scope.bindings.source = SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        card_subtypes: true,
        stack: true,
        caster_is_controller: payer == SpellCostPayer::SourceController,
        ..filter::Reads::default()
    };
    let lowered = lowering.field("spells", |lowering| {
        filter::lower_reading(lowering, &mut scope, reads, spells)
    })?;
    let readable = rule_inputs(&lowered.inputs)
        && lowered
            .predicate
            .as_ref()
            .is_none_or(vizier_content_magic::rule_adjustment_predicate_is_supported);
    if !readable {
        return Err(refuse(lowering, modifier));
    }
    if !increase
        && !lowered
            .predicate
            .as_ref()
            .is_none_or(vizier_content_magic::reduction_predicate_is_offerable)
    {
        return Err(lowering.refuse(
            "ObjectFilter",
            spells,
            NodeCapability::Engine("offer of a spell that its targets make cheaper"),
        ));
    }
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.require(Capability::CostCalculation);
    scope.emitter.push(Operation::EmitSpellCostAdjustment {
        payer,
        predicate: lowered.predicate,
        inputs,
        amount: units.generic + units.colored.map_or(0, ColoredCostReduction::total),
        increase,
    });
    if let Some(colored) = units.colored {
        let inputs = colored
            .units
            .into_iter()
            .chain([u8::from(colored.spills_into_generic)])
            .map(|value| scope.emitter.constant(i64::from(value)))
            .collect::<Vec<_>>();
        scope.emitter.push(Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentColored,
            inputs,
        });
    }
    if let Some(life) = units.life {
        let life = scope.emitter.constant(i64::from(life));
        scope.emitter.push(Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostChangeLife,
            inputs: vec![life],
        });
    }
    if let Some(register) = count {
        let register = scope.emitter.constant(i64::from(register));
        scope.emitter.push(Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentByCount,
            inputs: vec![register],
        });
    }
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// A cost rule with a counted amount, or for one spell by its place in the
/// turn, under a condition: "During your turn, ...". The condition program of
/// such a rule already holds its count, so the count takes the condition.
/// `None` is another body; a rule of a fixed amount keeps its guard.
pub(in crate::oracle_node) fn guarded_spell_cost(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &[ir::Ability],
) -> Option<Lowered<NodeAbility>> {
    let [
        inner @ ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Players(_),
            changes,
        },
    ] = then
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::SpellCost {
            spells,
            modifier: ir::SpellCostModifier::Reduce { reductions, .. },
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let counted = matches!(reductions.as_slice(), [ir::ManaReduction { color: None, amount }]
        if !matches!(amount, ir::Expr::Constant(_)));
    if !counted && !matches!(spells, ir::ObjectFilter::NthCast { .. }) {
        return None;
    }
    lowering.spell_cost_guard = Some(Box::new(condition.clone()));
    let lowered = lowering.field("then", |lowering| {
        crate::oracle_node::frame::lower_ability(lowering, inner)
    });
    let unused = lowering.spell_cost_guard.take().is_some();
    Some(lowered.and_then(|node| {
        if unused {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("condition of this cost rule"),
            ));
        }
        Ok(node)
    }))
}

/// "... cost {N} less to cast for each ..." and "... cost {X} less, where X
/// is ...": the permanent's ability counts, and its condition program holds
/// the count (rule 601.2f). The count is relative to the source and its
/// controller; a count that reads the spell or its caster is refused. `None`
/// is a rule whose amount is not counted.
pub(in crate::oracle_node) fn counted_spell_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    changes: &[ir::Change],
) -> Option<Lowered<NodeAbility>> {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::SpellCost {
            spells,
            modifier: modifier @ ir::SpellCostModifier::Reduce { reductions, .. },
        }),
    ] = changes
    else {
        return None;
    };
    let [
        ir::ManaReduction {
            color: None,
            amount,
        },
    ] = reductions.as_slice()
    else {
        return None;
    };
    if matches!(amount, ir::Expr::Constant(..)) {
        return None;
    }
    // The source owns the linked choice. The affected spell supplies
    // its colors at the point the total cost is fixed (rule 601.2f).
    if matches!(amount, ir::Expr::ChosenColorsOf(ir::ObjectRef::Source))
        && lowering.entry_value == Some(crate::oracle_node::replacement::EntryChoice::ColorPair)
        && lowering.spell_cost_guard.is_none()
        && matches!(
            lowering.zones.as_deref(),
            None | Some([crate::AbilityZone::Battlefield])
        )
        && caster(players) == Some(SpellCostPayer::SourceController)
        && matches!(spells, ir::ObjectFilter::Any)
        && matches!(
            modifier,
            ir::SpellCostModifier::Reduce {
                spill_into_generic: true,
                ..
            }
        )
    {
        return Some(Ok(library_access::restriction(
            crate::compiler_effects::constant_restriction_program(
                vec![1],
                RestrictionKind::SpellCostReductionPerChosenColor,
            ),
        )));
    }
    Some(counted_reduction(
        lowering, players, spells, modifier, amount,
    ))
}

/// Stack restrictions name the caster in the spell predicate. Bind only a
/// cast without an origin restriction and a single generic cost component.
pub(in crate::oracle_node) fn counted_stack_adjustment(
    lowering: &Lowering,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
) -> Option<NodeAbility> {
    if lowering.spell_cost_guard.is_some() {
        return None;
    }
    let ir::ObjectFilter::Cast {
        by: Some(players),
        from: None,
    } = spells
    else {
        return None;
    };
    let payer = caster(players)?;
    let ir::SpellCostModifier::Reduce {
        reductions,
        spill_into_generic: true,
    } = modifier
    else {
        return None;
    };
    let [
        ir::ManaReduction {
            color: None,
            amount,
        },
    ] = reductions.as_slice()
    else {
        return None;
    };
    let (units, set) = crate::oracle_node::values::scaled_object_count(amount)?;
    let (owners, zone, predicate) = crate::oracle_node::objects::player_cards(set)?;
    let owner = caster(owners)?;
    if owner != payer {
        return None;
    }
    // Only the affected spell can supply the name at the point the
    // discount is locked. The source is a different object.
    if payer == SpellCostPayer::SourceController
        && *zone == ir::EventZone::Graveyard
        && matches!(
            predicate,
            ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Affected)
        )
    {
        let program = vizier_content_magic::spell_graveyard_name_reduction_program(units);
        return Some(library_access::restriction(program));
    }
    None
}

fn counted_reduction(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
    amount: &ir::Expr,
) -> Lowered<NodeAbility> {
    // "The first spell you cast with {X}": the described spells, while no
    // earlier one of them was cast this turn.
    let (spells, place) = if let ir::ObjectFilter::NthCast {
        ordinal,
        spells: described,
        by,
        scope,
    } = spells
    {
        let place = super::ordinal_cost::ordinal_condition(
            lowering,
            players,
            spells,
            (ordinal, described, by.as_ref(), *scope),
        )?;
        (described.as_ref(), Some(place))
    } else {
        (spells, None)
    };
    let guard = match (lowering.spell_cost_guard.take().map(|guard| *guard), place) {
        (Some(guard), Some(place)) => Some(ir::Condition::AllOf(vec![guard, place])),
        (guard, place) => guard.or(place),
    };
    let guarded = guard.map(Box::new).map(|condition| ir::Expr::Conditional {
        condition,
        then: Box::new(amount.clone()),
        otherwise: Box::new(ir::Expr::Constant(0)),
    });
    let Some((per, value)) = casting::scaled(guarded.as_ref().unwrap_or(amount)) else {
        return Err(refuse(lowering, modifier));
    };
    let (condition, register) = lowering.field("amount", |lowering| {
        activation_cost::counted(lowering, value, "count of a spell cost change")
    })?;
    let program = filtered_adjustment(
        lowering,
        players,
        spells,
        modifier,
        Units::generic(per),
        false,
        Some(register),
    )?;
    let mut part = group::part(library_access::restriction(program), PartRole::Printed);
    part.condition = Some(condition);
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "",
        listed: false,
        declaration: None,
        parts: vec![part],
        catalog: None,
    })))
}

/// "Spells with the chosen name enchanted player casts": the syntax states
/// the player as a term of the filter. The player is the payer of the rule,
/// and the other terms describe the spell.
fn attached_caster(
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
) -> Option<(ir::PlayerSet, ir::ObjectFilter)> {
    let ir::PlayerSet::All = players else {
        return None;
    };
    let ir::ObjectFilter::AllOf(terms) = spells else {
        return None;
    };
    let (place, by) = terms.iter().enumerate().find_map(|(place, term)| {
        let ir::ObjectFilter::Cast {
            by: Some(by),
            from: None,
        } = term
        else {
            return None;
        };
        matches!(
            by,
            ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(object))
                if matches!(object.as_ref(), ir::ObjectRef::Source)
        )
        .then_some((place, by.clone()))
    })?;
    let mut rest = terms.clone();
    rest.remove(place);
    let rest = match <[ir::ObjectFilter; 1]>::try_from(rest) {
        Ok([only]) => only,
        Err(rest) => ir::ObjectFilter::AllOf(rest),
    };
    Some((by, rest))
}

pub(in crate::oracle_node) fn spell_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    modifier: &ir::SpellCostModifier,
) -> Lowered<Program> {
    let attached = attached_caster(players, spells);
    let (players, spells) = attached
        .as_ref()
        .map_or((players, spells), |(by, rest)| (by, rest));
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let everyone = matches!(players, ir::PlayerSet::All);
    let (kind, operands) = match modifier {
        ir::SpellCostModifier::Reduce {
            reductions,
            spill_into_generic,
        } => {
            let Some(units) = reduction_units(lowering, reductions, *spill_into_generic)? else {
                return Err(refuse(lowering, modifier));
            };
            if units.colored.is_none()
                && let Some(program) = fixed_reduction(
                    lowering,
                    players,
                    spells,
                    *spill_into_generic,
                    units.generic,
                )
            {
                return Ok(program);
            }
            return filtered_adjustment(lowering, players, spells, modifier, units, false, None);
        }
        ir::SpellCostModifier::Increase(cost) if let Some(life) = additional_life(cost) => {
            let units = Units {
                life: Some(life),
                ..Units::generic(0)
            };
            return filtered_adjustment(lowering, players, spells, modifier, units, true, None);
        }
        ir::SpellCostModifier::Increase(cost) => {
            let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
                return Err(refuse(lowering, modifier));
            };
            let [symbol] = symbols.as_slice() else {
                return Err(refuse(lowering, modifier));
            };
            if let ir::ObjectFilter::Color(spell_color) = spells
                && let ir::ManaSymbol::Generic(amount @ 1..) = symbol
                && everyone
            {
                let Some(spell_color) = vocabulary::color(lowering, spell_color)? else {
                    return Err(refuse(lowering, modifier));
                };
                (
                    RestrictionKind::SpellCostIncrease,
                    vec![i64::from(spell_color.runtime_bit()), i64::from(*amount)],
                )
            } else if let ir::ObjectFilter::Color(spell_color) = spells
                && let ir::ManaSymbol::Color(color) = symbol
                && controller
            {
                let Some(spell_color) = vocabulary::color(lowering, spell_color)? else {
                    return Err(refuse(lowering, modifier));
                };
                let Some(color) = vocabulary::color(lowering, color)? else {
                    return Err(refuse(lowering, modifier));
                };
                (
                    RestrictionKind::SpellColoredCostIncrease,
                    vec![
                        i64::from(spell_color.runtime_bit()),
                        i64::from(color.runtime_bit()),
                        1,
                    ],
                )
            } else if let ir::ManaSymbol::Generic(amount @ 1..) = symbol {
                let types = if matches!(spells, ir::ObjectFilter::Color(..)) {
                    None
                } else if matches!(spells, ir::ObjectFilter::Any) {
                    Some(0)
                } else if let ir::ObjectFilter::Not(inner) = spells {
                    vocabulary::type_mask(inner).map(|mask| -i64::from(mask))
                } else {
                    vocabulary::type_mask(spells).map(i64::from)
                };
                if let (Some(types), Some(payer)) = (types, caster(players)) {
                    (
                        RestrictionKind::SpellCostIncreaseForTypes,
                        vec![payer.operand(), types, i64::from(*amount)],
                    )
                } else {
                    let units = Units::generic(*amount);
                    return filtered_adjustment(
                        lowering, players, spells, modifier, units, true, None,
                    );
                }
            } else {
                return Err(refuse(lowering, modifier));
            }
        }
        ir::SpellCostModifier::Alternate {
            cost: ir::PlayCost::Alternate(ir::Operand::Cost(cost)),
            limit: None,
        } if controller
            && matches!(spells, ir::ObjectFilter::Any)
            // A cost of mana or of other parts is the offer's to state.
            && !offered_cost::states_offer(modifier)
            && matches!(
                lowering.zones.as_deref(),
                None | Some([crate::AbilityZone::Battlefield])
            ) =>
        {
            let [
                ir::CostPart::Keyword {
                    action: ir::CostKeyword::CollectEvidence,
                    amount: Some(ir::Expr::Constant(amount)),
                },
            ] = cost.parts.as_slice()
            else {
                return Err(refuse(lowering, modifier));
            };
            let Some(amount) = u16::try_from(*amount)
                .ok()
                .filter(|n| *n > 0 && *n <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            else {
                return Err(refuse(lowering, modifier));
            };
            (
                RestrictionKind::CollectEvidenceAlternativeCost,
                vec![i64::from(amount)],
            )
        }
        ir::SpellCostModifier::PayToReduce { cost, mana } if controller => {
            let Some(units) = life_for_color(cost, mana) else {
                return Err(refuse(lowering, modifier));
            };
            return filtered_adjustment(lowering, players, spells, modifier, units, false, None);
        }
        ir::SpellCostModifier::Alternate { .. } | ir::SpellCostModifier::AlternateDuring { .. }
            if offered_cost::states_offer(modifier) =>
        {
            let (program, added) = offered_cost::lower(lowering, players, spells, modifier)?;
            // A static ability reads an offer with such parts before here.
            return if added.is_empty() {
                Ok(program)
            } else {
                Err(refuse(lowering, modifier))
            };
        }
        ir::SpellCostModifier::Alternate { .. }
        | ir::SpellCostModifier::AlternateDuring { .. }
        | ir::SpellCostModifier::Minimum(_)
        | ir::SpellCostModifier::PayToReduce { .. }
        | ir::SpellCostModifier::Scaled { .. }
        | ir::SpellCostModifier::OptionalAdditional { .. } => {
            return Err(refuse(lowering, modifier));
        }
    };
    Ok(crate::compiler_effects::constant_restriction_program(
        operands, kind,
    ))
}
