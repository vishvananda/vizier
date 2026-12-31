//! What activating abilities costs, over the shared object predicate (rules
//! 602.2b and 601.2f): whose abilities, which objects, which class, how much
//! and the least total mana.
//!
//! The program is the adjustment of a spell cost with a marker: the predicate
//! reads the object whose ability is activated, and the payer is the player
//! who activates it.
//!
//! Work: linear in the atoms of the filter.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{ActivationClass, ActivationSourceControl, SpellCostPayer};
use vizier_rules::{Capability, Operation, Program, ProgramKind, RestrictionKind};

use super::bindings::{Scope, SourceBinding};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::{filter, player_rule, rule_change, vocabulary};

/// The abilities that a filter names: their class and a description of their
/// objects, as the atoms that must all hold.
struct Named<'a> {
    class: ActivationClass,
    objects: Vec<&'a ir::ObjectFilter>,
}

fn all_of(filter: &ir::ObjectFilter) -> &[ir::ObjectFilter] {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts
    } else {
        std::slice::from_ref(filter)
    }
}

fn class_atom(atom: &ir::ObjectFilter) -> Option<ActivationClass> {
    if let ir::ObjectFilter::Not(inner) = atom
        && matches!(
            inner.as_ref(),
            ir::ObjectFilter::OnStack(ir::StackTrait::Mana)
        )
    {
        Some(ActivationClass::Nonmana)
    } else if matches!(
        atom,
        ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Equip))
    ) {
        Some(ActivationClass::Equip)
    } else if matches!(
        atom,
        ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Exhaust))
    ) {
        Some(ActivationClass::Exhaust)
    } else if matches!(
        atom,
        ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::PowerUp))
    ) {
        Some(ActivationClass::PowerUp)
    } else if matches!(atom, ir::ObjectFilter::OnStack(ir::StackTrait::Loyalty)) {
        Some(ActivationClass::Loyalty)
    } else if matches!(
        atom,
        ir::ObjectFilter::OnStack(ir::StackTrait::Keyword(ir::AbilityKeyword::Ninjutsu))
    ) {
        Some(ActivationClass::Ninjutsu)
    } else {
        None
    }
}

/// `None` is a filter with an atom that this reader does not have.
fn named(abilities: &ir::ObjectFilter) -> Option<Named<'_>> {
    let mut named = Named {
        class: ActivationClass::Any,
        objects: Vec::new(),
    };
    let mut described = false;
    for atom in all_of(abilities) {
        if matches!(
            atom,
            ir::ObjectFilter::Any | ir::ObjectFilter::OnStack(ir::StackTrait::Activated)
        ) {
            continue;
        }
        if let Some(class) = class_atom(atom) {
            if named.class != ActivationClass::Any {
                return None;
            }
            named.class = class;
        } else if let ir::ObjectFilter::AbilityOf(objects) = atom
            && !described
        {
            described = true;
            named.objects.extend(all_of(objects));
        } else if matches!(atom, ir::ObjectFilter::TargetsAny(_)) {
            named.objects.push(atom);
        } else {
            return None;
        }
    }
    Some(named)
}

fn control_atom(atom: &ir::ObjectFilter) -> Option<ActivationSourceControl> {
    if matches!(
        atom,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        Some(ActivationSourceControl::You)
    } else if matches!(
        atom,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
            ir::PlayerRef::AbilityController
        ))
    ) {
        Some(ActivationSourceControl::Opponent)
    } else if matches!(
        atom,
        ir::ObjectFilter::InZone(ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        })
    ) {
        Some(ActivationSourceControl::YourGraveyard)
    } else {
        None
    }
}

/// The program of one change. `objects` is a description of the objects,
/// without the atom about their controller.
struct Change<'a> {
    payer: SpellCostPayer,
    class: ActivationClass,
    objects: &'a [&'a ir::ObjectFilter],
    amount: u32,
    count: Option<u16>,
    increase: bool,
    minimum: u32,
    /// The amount counts loyalty counters in place of mana.
    loyalty: bool,
}

fn emit(
    lowering: &mut Lowering,
    change: &Change<'_>,
    refuse: &dyn Fn(&mut Lowering) -> Refused,
) -> Lowered<Program> {
    // Cost modifiers are read from permanents (rule 611.3).
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    ) {
        return Err(refuse(lowering));
    }
    let mut control = ActivationSourceControl::Any;
    let mut atoms = Vec::new();
    for atom in change.objects {
        if let Some(named) = control_atom(atom) {
            if control != ActivationSourceControl::Any {
                return Err(refuse(lowering));
            }
            control = named;
        } else if matches!(atom, ir::ObjectFilter::SameObject(object) if !matches!(object, ir::ObjectRef::Source))
        {
            // Attached and other computed sources have their own restrictions.
            return Err(refuse(lowering));
        } else if !matches!(
            atom,
            ir::ObjectFilter::Any
                | ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        ) {
            atoms.push((*atom).clone());
        }
    }
    let described = if atoms.len() > 1 {
        Some(ir::ObjectFilter::AllOf(atoms))
    } else {
        atoms.pop()
    };
    let mut scope = Scope::default();
    scope.bindings.source = SourceBinding::Available;
    let (predicate, inputs) = if let Some(described) = &described {
        let reads = filter::Reads {
            source: true,
            card_subtypes: true,
            stack: true,
            caster_is_controller: change.payer == SpellCostPayer::SourceController,
            ..filter::Reads::default()
        };
        let lowered = lowering.field("abilities", |lowering| {
            filter::lower_reading(lowering, &mut scope, reads, described)
        })?;
        let readable = rule_change::rule_inputs(&lowered.inputs)
            && lowered
                .predicate
                .as_ref()
                .is_none_or(vizier_content_magic::activation_source_predicate_is_supported);
        if !readable {
            return Err(refuse(lowering));
        }
        let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
        (lowered.predicate, inputs)
    } else {
        (None, Vec::new())
    };
    scope.emitter.require(Capability::CostCalculation);
    scope.emitter.push(Operation::EmitSpellCostAdjustment {
        payer: change.payer,
        predicate,
        inputs,
        amount: change.amount,
        increase: change.increase,
    });
    if let Some(register) = change.count {
        let register = scope.emitter.constant(i64::from(register));
        scope.emitter.push(Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentByCount,
            inputs: vec![register],
        });
    }
    let operands = [
        control.operand(),
        change.class.operand(),
        change.minimum.into(),
    ]
    .map(|operand| scope.emitter.constant(operand));
    scope.emitter.push(Operation::EmitRestriction {
        kind: if change.loyalty {
            RestrictionKind::LoyaltyCostAdjustment
        } else {
            RestrictionKind::ActivationCostAdjustment
        },
        inputs: operands.to_vec(),
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// The generic mana that an increase adds (rule 601.2f), named by one mana
/// symbol or written as a cost of generic mana alone.
fn increase_amount(value: &ir::Operand) -> Option<u32> {
    if let ir::Operand::Cost(cost) = value
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
        && let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice()
    {
        Some(*amount)
    } else {
        vocabulary::generic_mana_operand(value)
    }
}

/// The loyalty counters that an increase adds to a cost: "an additional
/// [+1]" (rule 606.4).
fn added_loyalty(change: &ir::ActivationCostChange) -> Option<u32> {
    if let ir::ActivationCostChange::Increase(value) = change
        && let ir::Operand::Cost(cost) = &**value
        && let [ir::CostPart::Loyalty(ir::Expr::Constant(delta))] = cost.parts.as_slice()
    {
        u32::try_from(*delta).ok()
    } else {
        None
    }
}

/// A static rule that changes only activations of its own source. It remains
/// a separate continuous ability so losing it also loses the modification.
pub(super) fn own(
    lowering: &mut Lowering,
    abilities: &ir::ObjectFilter,
    change: &ir::ActivationCostChange,
) -> Lowered<Program> {
    let mut atoms = all_of(abilities).to_vec();
    atoms.push(ir::ObjectFilter::AbilityOf(Box::new(
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
    )));
    lower(
        lowering,
        &ir::PlayerSet::All,
        &ir::ObjectFilter::AllOf(atoms),
        change,
        None,
    )
}

/// "Activated abilities of ... cost {N} less to activate" and the increases.
pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    abilities: &ir::ObjectFilter,
    change: &ir::ActivationCostChange,
    floor: Option<i64>,
) -> Lowered<Program> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ActivationCostChange",
            change,
            NodeCapability::Engine("no cost program states this change of an activation cost"),
        )
    };
    let (amount, increase) = match change {
        ir::ActivationCostChange::Increase(value) => (increase_amount(value), true),
        ir::ActivationCostChange::Reduce(value) => (player_rule::reduction_amount(value), false),
        ir::ActivationCostChange::ReduceX { .. } | ir::ActivationCostChange::Additional(_) => {
            (None, false)
        }
    };
    let loyalty = added_loyalty(change);
    let (amount, increase) = loyalty.map_or((amount, increase), |counters| (Some(counters), true));
    let minimum = u32::try_from(floor.unwrap_or(0)).ok();
    let (Some(payer), Some(named), Some(amount), Some(minimum)) = (
        rule_change::caster(players),
        named(abilities),
        amount.filter(|amount| *amount > 0),
        minimum,
    ) else {
        return Err(refuse(lowering));
    };
    if increase && floor.is_some() || loyalty.is_some() && named.class != ActivationClass::Loyalty {
        return Err(refuse(lowering));
    }
    let change = Change {
        payer,
        class: named.class,
        objects: &named.objects,
        count: None,
        amount,
        increase,
        minimum,
        loyalty: loyalty.is_some(),
    };
    emit(lowering, &change, &refuse)
}

/// "You may pay {0} rather than pay the equip cost of the first equip ability
/// you activate each turn": the controller's offer of an alternative cost for
/// activations (rules 118.9 and 602.2b). `None` is another rule.
pub(super) fn keyword_offer(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> Option<[i64; 2]> {
    let ir::PlayerRule::KeywordCost {
        keyword,
        cards: ir::ObjectFilter::Any,
        change: ir::KeywordCostChange::Alternate(price),
        per: None,
        first_each_turn,
    } = rule
    else {
        return None;
    };
    let class = match keyword {
        ir::CostedKeyword::Equip => ActivationClass::Equip,
        ir::CostedKeyword::Cycling => ActivationClass::Cycling,
        ir::CostedKeyword::PowerUp => ActivationClass::PowerUp,
        ir::CostedKeyword::Adventure
        | ir::CostedKeyword::Bestow
        | ir::CostedKeyword::Blitz
        | ir::CostedKeyword::Boast
        | ir::CostedKeyword::Buyback
        | ir::CostedKeyword::Crew
        | ir::CostedKeyword::Dash
        | ir::CostedKeyword::Echo
        | ir::CostedKeyword::Flashback
        | ir::CostedKeyword::Foretell
        | ir::CostedKeyword::Morph
        | ir::CostedKeyword::Mutate
        | ir::CostedKeyword::Ninjutsu
        | ir::CostedKeyword::Plot
        | ir::CostedKeyword::Sneak
        | ir::CostedKeyword::Suspend
        | ir::CostedKeyword::TurnFaceUp
        | ir::CostedKeyword::Unearth
        | ir::CostedKeyword::Unlock
        | ir::CostedKeyword::Warp => return None,
    };
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let activations = if *first_each_turn {
        vizier_content_magic::OfferedActivations::First
    } else {
        vizier_content_magic::OfferedActivations::Each
    };
    (controller && vocabulary::generic_mana_operand(price) == Some(0))
        .then(|| [class.operand(), activations.operand()])
}

/// "Equip costs you pay cost {N} less" and "Cycling abilities you activate
/// cost {N} less to activate": the cost of a keyword whose cost is that of an
/// activated ability (rules 702.6a and 702.29a). `None` is another keyword or
/// rule.
pub(super) fn keyword_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Option<Lowered<Program>> {
    let ir::PlayerRule::KeywordCost {
        keyword,
        cards: ir::ObjectFilter::Any,
        change,
        per: None,
        first_each_turn: false,
    } = rule
    else {
        return None;
    };
    let class = match keyword {
        ir::CostedKeyword::Equip => ActivationClass::Equip,
        ir::CostedKeyword::Cycling => ActivationClass::Cycling,
        ir::CostedKeyword::Ninjutsu => ActivationClass::Ninjutsu,
        ir::CostedKeyword::Unlock => ActivationClass::Unlock,
        ir::CostedKeyword::Plot => ActivationClass::Plot,
        ir::CostedKeyword::Adventure
        | ir::CostedKeyword::Bestow
        | ir::CostedKeyword::Blitz
        | ir::CostedKeyword::Boast
        | ir::CostedKeyword::Buyback
        | ir::CostedKeyword::Crew
        | ir::CostedKeyword::Dash
        | ir::CostedKeyword::Echo
        | ir::CostedKeyword::Flashback
        | ir::CostedKeyword::Foretell
        | ir::CostedKeyword::Morph
        | ir::CostedKeyword::Mutate
        | ir::CostedKeyword::PowerUp
        | ir::CostedKeyword::Sneak
        | ir::CostedKeyword::Suspend
        | ir::CostedKeyword::TurnFaceUp
        | ir::CostedKeyword::Unearth
        | ir::CostedKeyword::Warp => return None,
    };
    let (amount, increase) = match change {
        ir::KeywordCostChange::Increase(value) => (vocabulary::generic_mana_operand(value), true),
        // "cost {2} less" names the amount by a mana symbol or by a
        // reduction symbol.
        ir::KeywordCostChange::Reduce(value) => (
            player_rule::reduction_amount(value)
                .or_else(|| vocabulary::generic_mana_operand(value)),
            false,
        ),
        ir::KeywordCostChange::Alternate(_) => return None,
    };
    let payer = rule_change::caster(players)?;
    let amount = amount.filter(|amount| *amount > 0)?;
    let change = Change {
        payer,
        class,
        objects: &[],
        count: None,
        amount,
        increase,
        minimum: 0,
        loyalty: false,
    };
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("a keyword cost change from outside the battlefield"),
        )
    };
    Some(emit(lowering, &change, &refuse))
}

/// A keyword cost reduction whose multiplier is evaluated on the battlefield
/// at activation (rules 602.2b and 601.2f). The condition program carries the
/// count, just as it does for counted changes of a spell cost.
pub(super) fn counted_keyword_cost(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    changes: &[ir::Change],
) -> Option<Lowered<super::NodeAbility>> {
    use super::group::{self, GroupKind, NodeGroup, PartRole};

    let [
        ir::Change::PlayerRule(
            rule @ ir::PlayerRule::KeywordCost {
                keyword: ir::CostedKeyword::Boast,
                cards: ir::ObjectFilter::Any,
                change: ir::KeywordCostChange::Reduce(value),
                per: Some(per),
                first_each_turn: false,
            },
        ),
    ] = changes
    else {
        return None;
    };
    let payer = rule_change::caster(players)?;
    let amount = player_rule::reduction_amount(value).filter(|amount| *amount > 0)?;
    let expression: &ir::Expr = per;
    let ir::Expr::CountObjects(objects) = expression else {
        return None;
    };
    if payer != SpellCostPayer::SourceController
        || !matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        )
    {
        return None;
    }
    Some(lowering.field("per", |lowering| {
        let (condition, register) = super::activation_cost::counted(
            lowering,
            expression,
            "count of an activation cost change",
        )?;
        let change = Change {
            payer,
            class: ActivationClass::Boast,
            objects: &[],
            amount,
            count: Some(register),
            increase: false,
            minimum: 0,
            loyalty: false,
        };
        let program = emit(lowering, &change, &|lowering| {
            lowering.refuse(
                "PlayerRule",
                rule,
                NodeCapability::Engine("a keyword cost change from outside the battlefield"),
            )
        })?;
        let mut part = group::part(
            super::library_access::restriction(program),
            PartRole::Printed,
        );
        part.condition = Some(condition);
        Ok(super::NodeAbility::Group(Box::new(NodeGroup {
            kind: GroupKind::Mechanic,
            keyword: "",
            listed: false,
            declaration: None,
            parts: vec![part],
            catalog: None,
        })))
    }))
}
