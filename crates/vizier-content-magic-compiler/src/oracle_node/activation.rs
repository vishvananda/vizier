//! Owner of `ir::Cost`, `ir::CostPart`, `ir::ActivationOrigin` and
//! `ir::ActivationLimits` for an activated ability: the cost its controller
//! pays and when they may activate it (rule 602).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::limits::{self, NodeLimits};
use super::{
    casting, cost, cost_alternatives, cost_chosen_together, cost_parts_library, counted_cost,
    vocabulary,
};
#[path = "activation_condition.rs"]
pub(super) mod activation_condition;
use crate::{
    ActivationAuthority, ActivationCondition, ActivationSourceDisposition, ActivationTiming,
    ActivationTracking, AdditionalCostSpec, ManaCostExpr, ManaKind, ManaSymbol,
    SourceCounterCostSpec,
};

const HAND: crate::AbilityZone = crate::AbilityZone::Hand;

/// The cost and the limits of an activated ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeActivation {
    /// The mana the cost names, or `None` when it names no mana.
    pub mana_cost: Option<ManaCostExpr>,
    /// Payment procedure for the mana component (rule 701.67).
    pub dynamic_mana_cost: Option<crate::ActivationManaCost>,
    /// One generic mana per counter on the source. This is a computed
    /// cost, with no X to announce or bind in the body.
    pub variable_mana_cost_counter: Option<crate::CounterKind>,
    /// "X can't be 0".
    pub x_not_zero: bool,
    /// What the objects of the cost must be together.
    pub chosen_cost_objects: Option<crate::CostObjectRelation>,
    /// "X is ...": the number that this program states.
    pub variable_mana_cost_value:
        Option<vizier_content_magic::StaticContributionValue<vizier_rules::Program>>,
    /// `{T}`: tap the source (rule 107.5).
    pub taps_source: bool,
    /// `{Q}`: untap the source (rule 107.6).
    pub untaps_source: bool,
    /// Where the cost puts the source: sacrificed or exiled.
    pub source_disposition: ActivationSourceDisposition,
    /// Counters the cost removes from the source (rule 118.3).
    pub source_counter_cost: Option<SourceCounterCostSpec>,
    /// A signed loyalty cost paid by the permanent (rule 606.4).
    pub loyalty_cost: Option<vizier_content_magic::LoyaltyCost>,
    /// The cost the ability pays beyond mana, `{T}` and the source: the
    /// permanents sacrificed, the cards discarded or the life paid.
    pub additional_costs: Vec<AdditionalCostSpec>,
    /// When the ability may be activated: "Activate only as a sorcery" (rule
    /// 307.5) or only during a window of the turn.
    pub timing: ActivationTiming,
    /// Facts the activator's objects or the source must satisfy.
    pub conditions: Vec<ActivationCondition>,
    /// The read-only program that a general condition asks.
    pub condition_program: Option<vizier_rules::Program>,
    pub graveyard_subtype: Option<String>,
    /// "Activate only once each turn" or "Activate only once".
    pub tracking: ActivationTracking,
    /// Who may activate the ability.
    pub authority: ActivationAuthority,
    /// The ability's own change to its generic mana cost.
    pub cost_adjustment: Option<crate::ActivationCostAdjustment<vizier_rules::Program>>,
    /// The kinds of mana that pay the X of the cost, where the ability
    /// names them.
    pub x_mana: Option<crate::ManaKindSet>,
    /// The zones the ability may be activated from (rule 113.6b), or
    /// `None` for the battlefield.
    pub zones: Option<Vec<crate::AbilityZone>>,
}

impl NodeActivation {
    /// An activation on the battlefield whose cost pays mana and tap
    /// symbols only, so the source is still the same object afterwards.
    pub(super) fn leaves_source_in_place(&self) -> bool {
        self.source_disposition == ActivationSourceDisposition::None
            && self.additional_costs.is_empty()
            && self.zones.is_none()
    }

    /// A cost can supply an ordered object before resolution reads its
    /// first object parameter. Life, player counters and source-only
    /// changes do not choose a separate object.
    pub(super) fn may_choose_cost_object(&self) -> bool {
        use crate::AdditionalCostExtension as Cost;
        self.additional_costs.iter().any(|cost| {
            !matches!(
                cost,
                AdditionalCostSpec::PayLife(_)
                    | AdditionalCostSpec::PutSourceCounters { .. }
                    | AdditionalCostSpec::Extension(
                        Cost::PayPlayerCounters { .. }
                            | Cost::ExertSource
                            | Cost::ForecastReveal { .. }
                    )
            )
        })
    }
}

/// Lower the origin, cost and limits of an ordinary activated ability.
pub fn lower_activation(
    lowering: &mut Lowering,
    origin: &ir::ActivationOrigin,
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Lowered<NodeActivation> {
    with_variable_mana(lowering, origin, cost, limits, false)
}

fn check_attached_tap(
    lowering: &mut Lowering,
    cost: &NodeActivation,
    printed_cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    attached_untapped: bool,
) -> Lowered<()> {
    let tap = cost
        .additional_costs
        .contains(&AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::TapAttachedPermanent,
        ));
    if tap && cost.source_disposition != ActivationSourceDisposition::None {
        return Err(lowering.refuse(
            "Cost",
            printed_cost,
            NodeCapability::Slot("attached tap with source disposition"),
        ));
    }
    if attached_untapped && !tap {
        return Err(lowering.refuse(
            "ActivationLimits",
            limits,
            NodeCapability::Binding("untapped attached permanent"),
        ));
    }
    Ok(())
}

/// The declaration distinguishes cycling and typecycling from otherwise
/// identical hand activations. Both must discard the source (702.29).
fn bind_cycling_cost(
    lowering: &mut Lowering,
    printed_cost: &ir::Cost,
    cost: &mut NodeActivation,
) -> Lowered<()> {
    if cost.source_disposition != ActivationSourceDisposition::Discard {
        return Err(lowering.field("cost", |l| {
            l.refuse(
                "Cost",
                printed_cost,
                NodeCapability::Slot("cycling source discard"),
            )
        }));
    }
    cost.source_disposition = ActivationSourceDisposition::Cycle;
    Ok(())
}

/// The shared placement planner pays from a live permanent controlled by the
/// payer. Other authorities and coupled source costs need their own
/// payment-order proof.
fn check_source_counter_payment(
    lowering: &mut Lowering,
    cost: &NodeActivation,
    printed_cost: &ir::Cost,
    authority: ActivationAuthority,
) -> Lowered<()> {
    let source_counter_changes = cost
        .additional_costs
        .iter()
        .filter(|cost| {
            matches!(
                cost,
                AdditionalCostSpec::PutSourceCounters { .. }
                    | AdditionalCostSpec::RemoveSourceCounters { .. }
            )
        })
        .count();
    if source_counter_changes > 0
        && (authority != ActivationAuthority::Controller
            || source_counter_changes != 1
            || cost.loyalty_cost.is_some()
            // One X bounds the mana and the removal together (107.3i). A
            // placement has no number that X states.
            || has_variable_mana(cost)
                && !cost.additional_costs.iter().any(|part| {
                    matches!(
                        part,
                        AdditionalCostSpec::RemoveSourceCounters {
                            count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                            ..
                        }
                    )
                })
            || cost.dynamic_mana_cost.is_some()
            || !counters_leave_first(cost)
            || cost.source_counter_cost.is_some())
    {
        let gap = if cost.source_disposition == ActivationSourceDisposition::None {
            NodeCapability::Slot("source counter payment context")
        } else {
            NodeCapability::Engine("counters taken from a source that the same cost moves")
        };
        return Err(lowering.refuse("Cost", printed_cost, gap));
    }
    Ok(())
}

/// The payment takes counters off the source before it moves the source, so
/// "remove X counters from this artifact and exile it" is paid in that order
/// (rule 601.2h). A placement on a source that leaves has no reading.
fn counters_leave_first(cost: &NodeActivation) -> bool {
    cost.source_disposition == ActivationSourceDisposition::None
        || cost.source_disposition == ActivationSourceDisposition::Exile
            && cost.zones.is_none()
            && !cost
                .additional_costs
                .iter()
                .any(|part| matches!(part, AdditionalCostSpec::PutSourceCounters { .. }))
}

/// The activation frame checks that X is consumed by the target count
/// or the resolution program. Standalone costs have no such binding.
pub(super) fn with_variable_mana(
    lowering: &mut Lowering,
    origin: &ir::ActivationOrigin,
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    allow_x: bool,
) -> Lowered<NodeActivation> {
    let cycling = matches!(origin, ir::ActivationOrigin::Cycling { .. });
    let ordinary = matches!(origin, ir::ActivationOrigin::Ordinary);
    let forecast = matches!(limits.keyword, Some(ir::ActivatedKeyword::Forecast));
    let crew = matches!(origin, ir::ActivationOrigin::Crew);
    let printed_cost = cost;
    let origin = lowering.field("origin", |lowering| match origin {
        // Equip is an activated ability of the Equipment: its controller
        // may activate it only as a sorcery, and it attaches the source to
        // a creature they control (rule 702.6a). The ability's limits name
        // the timing and its body the attachment; `attachment::equip`
        // completes the target after the body lowers.
        ir::ActivationOrigin::Ordinary
        | ir::ActivationOrigin::Crew
        | ir::ActivationOrigin::Equip => Ok(()),
        // Cycling is an activated ability that functions in the hand (rule
        // 702.29a); the scoped frame supplies the zone and its cost
        // discards the source.
        ir::ActivationOrigin::Cycling { .. } if lowering.zones == Some(vec![HAND]) => Ok(()),
        ir::ActivationOrigin::Cycling { .. } => Err(lowering.refuse(
            "ActivationOrigin",
            origin,
            NodeCapability::Slot("cycling outside the hand"),
        )),
    });
    let cost = lowering.field("cost", |lowering| {
        if ordinary
            && let [ir::CostPart::Loyalty(expression)] = cost.parts.as_slice()
            && let Some(loyalty) = loyalty_cost(expression)
        {
            Ok(NodeActivation {
                loyalty_cost: Some(loyalty),
                ..empty()
            })
        } else if ordinary && let [ir::CostPart::Repeated { part, times: ir::Expr::CountCounters {
            kind: Some(kind), information: ir::Information::CurrentOrLastKnown,
            recipients,
        }}] = cost.parts.as_slice()
            && matches!(recipients.as_ref(), ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)))
            && matches!(part.as_ref(), ir::CostPart::Mana(symbols) if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)]))
        {
            let counter = super::vocabulary::counter_kind(lowering, kind)?;
            Ok(NodeActivation {
                mana_cost: Some(ManaCostExpr { symbols: vec![ManaSymbol::Variable] }),
                variable_mana_cost_counter: Some(counter),
                ..empty()
            })
        } else if ordinary && let [ir::CostPart::ManaCostOf(host)] = cost.parts.as_slice()
            && attached_cost_object(lowering,host) {
            Ok(NodeActivation{
                dynamic_mana_cost: Some(crate::ActivationManaCost::AttachedObjectManaCost),
                ..empty()
            })
        } else if crew {
            crew_cost(lowering, cost)
        } else {
            cost_with_variable_mana(
                lowering,
                cost,
                (ordinary || cycling) && allow_x,
                forecast && ordinary,
                ordinary,
            )
        }
    });
    let printed_limits = limits;
    let counter_x = counter_defined_x(lowering, limits);
    let stated_x = counter_x
        .is_none()
        .then(|| super::activation_stated_x::lower(lowering, limits))
        .flatten();
    let mut normalized_limits = limits.clone();
    if counter_x.is_some()
        || stated_x.is_some()
        || allow_x
            && matches!(
                limits.modifiers.as_slice(),
                [ir::Change::ActivationRule(ir::ActivationRule::XNotZero)]
            )
    {
        // The frame admits this restriction only when the emitted procedure enforces it.
        normalized_limits.modifiers.clear();
    }
    let limits = lowering.field("limits", |lowering| {
        limits::lower_limits(lowering, &normalized_limits)
    });
    origin?;
    let NodeLimits {
        timing,
        conditions,
        condition_program,
        graveyard_subtype,
        tracking,
        authority,
        attached_untapped,
        cost_adjustment,
        x_mana,
    } = limits?;
    // Crew may be activated at any time by its controller (rule 702.122a).
    let unlimited = timing == ActivationTiming::Any
        && conditions.is_empty()
        && graveyard_subtype.is_none()
        && tracking == ActivationTracking::None
        && authority == ActivationAuthority::Controller;
    if crew && !unlimited {
        return Err(lowering.field("limits", |lowering| {
            lowering.refuse(
                "ActivationLimits",
                printed_limits,
                NodeCapability::Engine("limit on crewing"),
            )
        }));
    }
    let mut cost = adjusted(lowering, cost?, cost_adjustment, crew, printed_limits)?;
    if cycling {
        bind_cycling_cost(lowering, printed_cost, &mut cost)?;
    }
    check_attached_tap(
        lowering,
        &cost,
        printed_cost,
        printed_limits,
        attached_untapped,
    )?;
    if let Some(counter) = counter_x {
        if !ordinary
            || authority != ActivationAuthority::Controller
            || cost.variable_mana_cost_counter.is_some()
            || !cost
                .mana_cost
                .as_ref()
                .is_some_and(|mana| mana.symbols.contains(&ManaSymbol::Variable))
        {
            return Err(lowering.refuse(
                "ActivationLimits",
                printed_limits,
                NodeCapability::Binding("counter-defined X"),
            ));
        }
        cost.variable_mana_cost_counter = Some(counter);
    }
    if let Some(value) = stated_x {
        super::activation_stated_x::attach(lowering, printed_limits, &mut cost, value, ordinary)?;
    }
    bind_spent_x(lowering, printed_limits, &mut cost, x_mana)?;
    if conditions.iter().any(|condition| {
        matches!(
            condition.value,
            crate::ActivationConditionValue::CreatureCardsAboveSource
        )
    }) && lowering.zones.as_deref() != Some(&[crate::AbilityZone::Graveyard])
    {
        return Err(lowering.refuse(
            "ActivationLimits",
            printed_limits,
            NodeCapability::Binding("source graveyard"),
        ));
    }
    if forecast {
        check_forecast_payment(lowering, &cost, printed_cost, ordinary)?;
    }
    if cost.dynamic_mana_cost == Some(crate::ActivationManaCost::AttachedObjectManaCost)
        && authority != ActivationAuthority::AttachedController
    {
        return Err(lowering.refuse(
            "ActivationLimits",
            printed_limits,
            NodeCapability::Binding("controller paying the attached object's mana cost"),
        ));
    }
    check_source_counter_payment(lowering, &cost, printed_cost, authority)?;
    // Loyalty abilities share the permanent's activation limit, even
    // when the player chooses a different ability (rule 606.3).
    let tracking = if cost.loyalty_cost.is_some() {
        if timing != ActivationTiming::Sorcery
            || !conditions.is_empty()
            || graveyard_subtype.is_some()
            || !matches!(
                tracking,
                ActivationTracking::None | ActivationTracking::OnceEachTurn
            )
            || authority != ActivationAuthority::Controller
            || lowering.zones.is_some()
        {
            return Err(lowering.refuse(
                "ActivationLimits",
                printed_limits,
                NodeCapability::Engine("limit on loyalty abilities"),
            ));
        }
        ActivationTracking::OnceEachTurn
    } else {
        tracking
    };
    Ok(NodeActivation {
        timing,
        conditions,
        condition_program,
        graveyard_subtype,
        tracking,
        authority,
        ..cost
    })
}

/// "Spend only ... mana on X": the restriction names the one X of the mana
/// cost (rule 107.3a).
fn bind_spent_x(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    cost: &mut NodeActivation,
    x_mana: Option<crate::ManaKindSet>,
) -> Lowered<()> {
    if x_mana.is_none() {
        return Ok(());
    }
    let announced = cost.mana_cost.as_ref().is_some_and(|mana| {
        let variable = mana
            .symbols
            .iter()
            .filter(|symbol| matches!(symbol, ManaSymbol::Variable));
        variable.count() == 1
    });
    if !announced || cost.variable_mana_cost_counter.is_some() {
        return Err(lowering.refuse(
            "ActivationLimits",
            limits,
            NodeCapability::Binding("mana spent on X"),
        ));
    }
    cost.x_mana = x_mana;
    Ok(())
}

/// Forecast pays mana and reveals the card from the hand, and nothing else.
fn check_forecast_payment(
    lowering: &mut Lowering,
    cost: &NodeActivation,
    printed_cost: &ir::Cost,
    ordinary: bool,
) -> Lowered<()> {
    if !ordinary
        || lowering.zones != Some(vec![HAND])
        || cost
            .mana_cost
            .as_ref()
            .is_none_or(|mana| mana.symbols.contains(&ManaSymbol::Variable))
        || !matches!(
            cost.additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ForecastReveal { .. }
            )]
        )
        || cost.taps_source
        || cost.untaps_source
        || cost.source_disposition != ActivationSourceDisposition::None
        || cost.source_counter_cost.is_some()
        || cost.loyalty_cost.is_some()
        || cost.dynamic_mana_cost.is_some()
        || cost.variable_mana_cost_counter.is_some()
    {
        // `additional_costs_for_subject` drops the reveal from the payment,
        // and `forecast::can_reveal` admits it only as the sole cost.
        let gap = if cost.additional_costs.len() > 1 {
            NodeCapability::Engine("a forecast cost beyond mana and the reveal")
        } else {
            NodeCapability::Slot("forecast payment context")
        };
        return Err(lowering.refuse("Cost", printed_cost, gap));
    }
    Ok(())
}

/// A cost adjustment changes a printed mana cost. A loyalty, computed or
/// borrowed cost has its own payment procedure.
fn adjusted(
    lowering: &mut Lowering,
    mut cost: NodeActivation,
    adjustment: Option<crate::ActivationCostAdjustment<vizier_rules::Program>>,
    crew: bool,
    limits: &ir::ActivationLimits,
) -> Lowered<NodeActivation> {
    if adjustment.is_some()
        && (crew
            || cost.loyalty_cost.is_some()
            || cost.dynamic_mana_cost.is_some()
            || cost.variable_mana_cost_counter.is_some()
            || cost.mana_cost.is_none())
    {
        return Err(lowering.refuse(
            "ActivationLimits",
            limits,
            NodeCapability::Slot("activation cost adjustment"),
        ));
    }
    cost.cost_adjustment = adjustment;
    Ok(cost)
}

/// Waterbend permits tapping controlled artifacts and creatures for the
/// generic component only (701.67a-b). The symbols are the mana of the cost
/// and the procedure lets the mana owner account for the helpers. A source
/// that the cost taps is reserved and does not help
/// (`available_mana_abilities_for_subject`). Returns whether the cost already
/// had a mana part.
fn waterbend(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    symbols: &[ir::ManaSymbol],
    allow_x: bool,
) -> Lowered<bool> {
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
        || symbols.is_empty()
        || !symbols.iter().all(|symbol| match symbol {
            ir::ManaSymbol::Generic(_) | ir::ManaSymbol::Color(_) => true,
            ir::ManaSymbol::X => allow_x,
            ir::ManaSymbol::Snow
            | ir::ManaSymbol::Hybrid(..)
            | ir::ManaSymbol::Phyrexian(_)
            | ir::ManaSymbol::MonocoloredHybrid(_)
            | ir::ManaSymbol::Rainbow => false,
        })
    {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Slot("fixed waterbend activation"),
        ));
    }
    let symbols = lowering.each("Waterbend", symbols, super::mechanic_cast::mana_symbol)?;
    activation.dynamic_mana_cost = Some(crate::ActivationManaCost::Waterbend);
    Ok(activation
        .mana_cost
        .replace(ManaCostExpr { symbols })
        .is_some())
}

/// Crew N: "Tap any number of untapped creatures you control with total
/// power N or greater" (rule 702.122a). The catalog holds the payment as
/// one additional cost whose creatures exclude the source, which may be
/// crewed while it is not yet a creature (rule 702.122d).
fn crew_cost(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<NodeActivation> {
    let payment = match cost.parts.as_slice() {
        [ir::CostPart::Constrained { constraints, part }] => total_power_tap(constraints, part),
        _ => None,
    };
    let Some((minimum_power, true)) = payment else {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("crew cost")));
    };
    let mut activation = empty();
    activation
        .additional_costs
        .push(total_power_payment(minimum_power, true));
    Ok(activation)
}

/// The payment of a constraint that the relation of chosen objects does not
/// hold: a total power to tap, or an exile from one graveyard.
fn constrained_payment(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    constraints: &[ir::SelectionConstraint],
    inner: &ir::CostPart,
) -> Lowered<AdditionalCostSpec> {
    match total_power_tap(constraints, inner) {
        Some((minimum_power, exclude_source)) => {
            Ok(total_power_payment(minimum_power, exclude_source))
        }
        None => cost::constrained_graveyard_exile(lowering, part, constraints, inner),
    }
}

fn total_power_payment(minimum_power: u16, exclude_source: bool) -> AdditionalCostSpec {
    AdditionalCostSpec::Extension(crate::AdditionalCostExtension::TapCreaturesTotalPower {
        minimum_power,
        exclude_source,
    })
}

/// "Tap any number of untapped creatures you control with total power N or
/// greater", with or without "other than" the source: the least power, and
/// whether the source is left out.
fn total_power_tap(
    constraints: &[ir::SelectionConstraint],
    part: &ir::CostPart,
) -> Option<(u16, bool)> {
    use ir::{ObjectFilter, ObjectRef, ObjectSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let [
        ir::SelectionConstraint::TotalProperty {
            property: ir::Property::Power,
            comparison: ir::Comparison::GreaterOrEqual,
            amount: ir::Expr::Constant(power),
        },
    ] = constraints
    else {
        return None;
    };
    let ir::CostPart::ChangeTapState {
        selections,
        symbol: false,
        tapped: true,
    } = part
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::AnyNumber),
            objects:
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ObjectFilter::AllOf(filters),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let [
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        rest @ ..,
    ] = filters.as_slice()
    else {
        return None;
    };
    let (exclude_source, untapped) = match rest {
        [ObjectFilter::Not(other), ObjectFilter::Not(untapped)]
            if matches!(other.as_ref(), ObjectFilter::SameObject(ObjectRef::Source)) =>
        {
            (true, untapped)
        }
        [ObjectFilter::Not(untapped)] => (false, untapped),
        _ => return None,
    };
    if !matches!(untapped.as_ref(), ObjectFilter::Tapped) {
        return None;
    }
    let power = u16::try_from(*power).ok().filter(|power| *power > 0)?;
    Some((power, exclude_source))
}

/// Each half of a Room has a separate sorcery-speed unlock cost.
pub(crate) fn unlock_door(cost: ManaCostExpr, door: crate::RoomDoor) -> super::NodeAbility {
    let program = crate::compiler_room::door_program(
        crate::RoomUnlock::Door(door),
        true,
        true,
        crate::AbilityKind::Activated,
    );
    super::NodeAbility::Activated(super::NodeActivated {
        activation: NodeActivation {
            mana_cost: Some(cost),
            timing: ActivationTiming::Sorcery,
            ..empty()
        },
        body: super::NodeBody::from_program(program),
        mana_ability: false,
        keyword: None,
        equip: false,
    })
}

pub(super) fn empty() -> NodeActivation {
    NodeActivation {
        mana_cost: None,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        x_not_zero: false,
        chosen_cost_objects: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        loyalty_cost: None,
        additional_costs: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        condition_program: None,
        graveyard_subtype: None,
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        x_mana: None,
        zones: None,
    }
}

pub(super) fn lower_cost(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<NodeActivation> {
    cost_with_variable_mana(lowering, cost, false, false, false)
}

pub(super) fn cost_with_variable_mana(
    lowering: &mut Lowering,
    cost: &ir::Cost,
    allow_x: bool,
    forecast: bool,
    blight_components: bool,
) -> Lowered<NodeActivation> {
    let mut activation = empty();
    let parts = lowering.each("parts", &cost.parts, |lowering, part| {
        lower_part(
            lowering,
            &mut activation,
            part,
            allow_x,
            forecast,
            blight_components,
        )
    });
    parts?;
    // The test reads every chosen object, so no other part may take one.
    if activation.chosen_cost_objects.is_some()
        && (activation.additional_costs.is_empty()
            || activation
                .additional_costs
                .windows(2)
                .any(|pair| pair[0] != pair[1]))
    {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("a cost that constrains the chosen objects together"),
        ));
    }
    if activation
        .additional_costs
        .iter()
        .any(|part| matches!(part, AdditionalCostSpec::RemoveCounters { .. }))
        && (!blight_components || cost.parts.len() != 1)
    {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("a distributed counter removal beside another cost part"),
        ));
    }
    if activation.taps_source && activation.untaps_source {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("tap and untap cost")));
    }
    if blight_components
        && activation.additional_costs.len() == 1
        && activation.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Blight(_))
            )
        })
        && !canonical_blight_parts(&cost.parts)
    {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("blight cost order")));
    }
    if activation.additional_costs.len() == 1
        && activation.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Blight(_))
            )
        })
        && (activation.source_disposition != ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || activation.mana_cost.is_some()
            || activation.dynamic_mana_cost.is_some())
        && !(blight_components && canonical_blight_parts(&cost.parts))
    {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Slot("blight cost combination"),
        ));
    }
    // The deployed activation planner pays mana and the tap symbol before
    // its one evidence selection. Other component orders need their own proof.
    if activation.additional_costs.iter().any(|part| {
        matches!(
            part,
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::CollectEvidence(_))
        )
    }) && !canonical_evidence_parts(&cost.parts)
    {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Slot("collect evidence cost order"),
        ));
    }
    if cost_alternatives::conflicts(&activation) {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("cost combination")));
    }
    exclude_exiled_source(&mut activation);
    if takes_counters_from_departing_source(&activation) {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("counters taken from a source that the same cost moves"),
        ));
    }
    let mana_x = activation
        .mana_cost
        .as_ref()
        .is_some_and(|mana| mana.symbols.contains(&ManaSymbol::Variable));
    if counted_cost::conflicts(&activation.additional_costs, mana_x) {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("two numbers of one cost that one X cannot state"),
        ));
    }
    if !casting::components::combinable(&activation.additional_costs) {
        return Err(lowering.refuse("Cost", cost, casting::components::UNPAYABLE_LIST));
    }
    Ok(activation)
}

/// A source that the cost exiles from the graveyard is not also one of the
/// other cards that the cost exiles from it (rules 118.3 and 601.2h).
fn exclude_exiled_source(activation: &mut NodeActivation) {
    if activation.source_disposition != ActivationSourceDisposition::Exile {
        return;
    }
    for part in &mut activation.additional_costs {
        if let AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { exclude_source, .. },
        ) = part
        {
            *exclude_source = true;
        }
    }
}

/// The payment refuses a chosen source that the same cost moves, so counters
/// that could come from it cannot be offered.
fn takes_counters_from_departing_source(activation: &NodeActivation) -> bool {
    activation.source_disposition != ActivationSourceDisposition::None
        && activation.additional_costs.iter().any(|part| {
            matches!(
                part,
                AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::RemoveCountersExact { .. }
                        | crate::AdditionalCostExtension::RemoveAnyCounters { .. }
                )
            )
        })
}

/// The gap of a tap state part that no arm of `lower_part` admits.
fn untap_gap(taps_source: bool) -> NodeCapability {
    NodeCapability::Engine(if taps_source {
        "an untap part that could take the source which {T} taps"
    } else {
        "an untap cost without the untap symbol"
    })
}

/// A cost that names the object that granted the ability.
fn granting_cost(activation: &mut NodeActivation, cost: crate::AdditionalCostExtension) {
    activation
        .additional_costs
        .push(AdditionalCostSpec::Extension(cost));
}

fn lower_part(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    allow_x: bool,
    forecast: bool,
    ordinary: bool,
) -> Lowered<()> {
    let repeated = match part {
        // Only an ordinary activation keeps the payment procedure.
        ir::CostPart::Waterbend(symbols) if ordinary && !forecast => {
            waterbend(lowering, activation, part, symbols, allow_x)?
        }
        // A movement of several selections is a list: each selection is a
        // part, as "this card and two other cards" states.
        ir::CostPart::Move {
            selections,
            destination: destination @ ir::MovementDestination::Exile { .. },
        } if selections.len() > 1 => {
            for selection in selections {
                let single = ir::CostPart::Move {
                    selections: vec![selection.clone()],
                    destination: destination.clone(),
                };
                lower_part(lowering, activation, &single, allow_x, forecast, ordinary)?;
            }
            false
        }
        part if let Some(cost) = granting_payment(part) => {
            granting_cost(activation, cost);
            false
        }
        ir::CostPart::PutCounters(..) if let Some(amount) = blight_by_counters(part) => {
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::Blight(amount),
                ));
            false
        }
        part if let Some(amount) = counted_cost::part_amount(part) => {
            if amount == vizier_content_magic::CostAmount::ChosenX && !allow_x {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Engine("an X that this program does not hold"),
                ));
            }
            let payment = counted_cost::lower(lowering, part, amount, false)?;
            activation.additional_costs.push(payment);
            false
        }
        ir::CostPart::Mana(symbols) => {
            let symbols = lowering.each("Mana", symbols, |lowering, symbol| {
                if allow_x && matches!(symbol, ir::ManaSymbol::X) {
                    Ok(Some(ManaSymbol::Variable))
                } else {
                    lower_symbol(lowering, symbol)
                }
            })?;
            // "{0}" is a cost of no mana that the controller still pays
            // (rule 118.5).
            let symbols = symbols.into_iter().flatten().gather();
            activation
                .mana_cost
                .replace(ManaCostExpr { symbols })
                .is_some()
        }
        ir::CostPart::TapSymbol => std::mem::replace(&mut activation.taps_source, true),
        ir::CostPart::ChangeTapState {
            selections,
            tapped: false,
            symbol: true,
        } if source_only(selections) => std::mem::replace(&mut activation.untaps_source, true),
        ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        } => dispose(activation, ActivationSourceDisposition::Sacrifice),
        ir::CostPart::Move {
            selections,
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
        } if source_only(selections)
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            dispose(activation, ActivationSourceDisposition::Exile)
        }
        ir::CostPart::Mill { .. }
        | ir::CostPart::Move { .. }
        | ir::CostPart::PlayerAction { .. }
            if ordinary && let Some(payment) = cost_parts_library::part(part) =>
        {
            activation.additional_costs.push(payment);
            false
        }
        // "Exile a card from your hand:" (rule 602.2b).
        ir::CostPart::Move {
            selections,
            destination,
        } if ordinary
            && let Some((1, color, false)) =
                super::casting::components::hand_exile(selections, destination) =>
        {
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ExileCardFromHand {
                        color,
                        mana_value_x: false,
                    },
                ));
            false
        }
        ir::CostPart::Move {
            selections,
            destination,
        } => {
            let payment = cost::activation_move(lowering, part, selections, destination)?;
            activation.additional_costs.push(payment);
            false
        }
        ir::CostPart::ChangeTapState {
            selections,
            tapped,
            symbol: false,
        } => tap_state_part(lowering, activation, part, (selections, *tapped))?,
        ir::CostPart::ChangeTapState { .. } => {
            let gap = untap_gap(activation.taps_source);
            return Err(lowering.refuse("CostPart", part, gap));
        }
        ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::AttachedTo(host)),
            choose: None,
        } if matches!(host.as_ref(), ir::ObjectRef::Source)
            && lowering.host
                == Some(super::context::Host::Typed(crate::PermanentType::Creature)) =>
        {
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::SacrificeAttachedCreature,
                ));
            false
        }
        ir::CostPart::Sacrifice { objects, choose } => {
            let cost = cost::lower_sacrifice(lowering, part, objects, choose.as_ref())?;
            activation.additional_costs.push(cost);
            false
        }
        // "Discard X cards" (rule 107.3a).
        ir::CostPart::Discard {
            count,
            filter,
            random,
        } => discard_part(
            lowering,
            activation,
            part,
            (count, filter, *random),
            allow_x,
        )?,
        // Exert is a source-bound activation cost (CR 701.43); it does
        // not tap the source and a permanent may be exerted again.
        ir::CostPart::Exert(ir::ObjectRef::Source) => {
            require_battlefield(lowering, part, "exert activation zone")?;
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ExertSource,
                ));
            false
        }
        ir::CostPart::Exert(..) => {
            return Err(lowering.refuse("CostPart", part, NodeCapability::Slot("exert source")));
        }
        ir::CostPart::ExiledToGraveyard(set) => {
            let cost = cost::exiled_to_graveyard(lowering, part, set)?;
            activation.additional_costs.push(cost);
            false
        }
        ir::CostPart::DiscardHand => {
            require_battlefield(lowering, part, "discard hand activation zone")?;
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::DiscardHand,
                ));
            false
        }
        ir::CostPart::PutCounters(placements) => {
            source_counter(lowering, activation, part, placements)?
        }
        ir::CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount: Some(ir::Expr::Constant(amount)),
        } => {
            let amount = printed_amount(lowering, part, *amount, "collect evidence amount")?;
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::CollectEvidence(
                        vizier_content_magic::EvidenceRequirement::Fixed(amount),
                    ),
                ));
            false
        }
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(ir::Expr::Constant(amount)),
        } => {
            let amount = printed_amount(lowering, part, *amount, "blight amount")?;
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::Blight(amount),
                ));
            false
        }
        ir::CostPart::Energy(..) => {
            activation
                .additional_costs
                .push(cost::lower_energy(lowering, part)?);
            false
        }
        ir::CostPart::Life(ir::Expr::AnnouncedX) if allow_x => {
            activation
                .additional_costs
                .push(AdditionalCostSpec::PayLife(crate::NumberExpr::Variable(
                    crate::NumberVariable::ChosenX,
                )));
            false
        }
        ir::CostPart::Life(amount) => {
            let cost = cost::lower_life(lowering, part, amount)?;
            activation.additional_costs.push(cost);
            false
        }
        // "Reveal a blue card in your hand" (rule 701.20a). The card stays.
        ir::CostPart::Reveal {
            count: ir::Count::Exactly(ir::Expr::Constant(count)),
            filter,
            random: false,
        } if !forecast
            && let Some(card) = cost::revealed_card(filter)
            && let Some(count) = u16::try_from(*count).ok().filter(|count| *count > 0) =>
        {
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::RevealCardsFromHand { card, count },
                ));
            false
        }
        ir::CostPart::Reveal {
            count,
            filter,
            random,
        } => {
            let payment = cost::forecast_reveal(lowering, part, count, filter, *random, forecast)?;
            activation.additional_costs.push(payment);
            false
        }
        ir::CostPart::RemoveCounters { removals }
            if allow_x && let Some(kind) = cost::announced_removal(removals) =>
        {
            let counter = vocabulary::counter_kind(lowering, kind)?;
            activation
                .additional_costs
                .push(AdditionalCostSpec::RemoveSourceCounters {
                    counter,
                    count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                });
            false
        }
        ir::CostPart::RemoveCounters { removals }
            if let Some(payment) = cost::distributed_removal(lowering, removals) =>
        {
            activation.additional_costs.push(payment);
            false
        }
        ir::CostPart::RemoveCounters { removals } if cost::removes_from_chosen(removals) => {
            let cost = cost::chosen_removal(lowering, part, removals)?;
            activation.additional_costs.push(cost);
            false
        }
        ir::CostPart::RemoveCounters { removals } if cost::any_kind_from_source(removals) => {
            let cost = cost::source_any_removal(lowering, part, removals)?;
            activation.additional_costs.push(cost);
            false
        }
        ir::CostPart::RemoveCounters { removals } => {
            let cost = cost::lower_counters(lowering, part, removals)?;
            activation.source_counter_cost.replace(cost).is_some()
        }
        ir::CostPart::Constrained {
            constraints,
            part: inner,
        } => {
            if cost_chosen_together::keeps(lowering, activation, part, constraints, ordinary)? {
                return lower_part(lowering, activation, inner, allow_x, forecast, ordinary);
            }
            let payment = constrained_payment(lowering, part, constraints, inner)?;
            activation.additional_costs.push(payment);
            false
        }
        ir::CostPart::Choice(options) => {
            cost_alternatives::in_activation(lowering, activation, part, options)?
        }
        ir::CostPart::ManaCostOf(..)
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Draw { .. }
        | ir::CostPart::Mill { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Repeated { .. }
        | ir::CostPart::PlayerAction { .. }
        | ir::CostPart::ManaWithX { .. }
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::Keyword { .. }
        | ir::CostPart::Unattach(..)
        | ir::CostPart::Unspecialize(..)
        | ir::CostPart::Behold { .. }
        | ir::CostPart::RevealTop(..)
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ObjectAction { .. }
        | ir::CostPart::ManaFromTreasure(..)
        | ir::CostPart::ShuffleFromHand
        | ir::CostPart::PlayFromTop(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::MoveCounters { .. }
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::SpendPrintedResource { .. }
        | ir::CostPart::EnergyEqualToOwnManaValue => {
            let gap = super::cost_gaps::printed(part);
            return Err(lowering.refuse("CostPart", part, gap));
        }
    };
    if repeated {
        return Err(lowering.refuse("CostPart", part, NodeCapability::Slot("repeated cost part")));
    }
    Ok(())
}

/// A part that the engine pays only from a permanent on the battlefield.
fn require_battlefield(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    slot: &'static str,
) -> Lowered<()> {
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
    {
        return Err(lowering.refuse("CostPart", part, NodeCapability::Slot(slot)));
    }
    Ok(())
}

/// The amount that a cost keyword prints: a positive number the engine can hold.
fn printed_amount(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    amount: i64,
    slot: &'static str,
) -> Lowered<u16> {
    let Some(amount) = u16::try_from(amount).ok().filter(|amount| *amount > 0) else {
        return Err(lowering.refuse("CostPart", part, NodeCapability::Slot(slot)));
    };
    Ok(amount)
}

/// "Tap an untapped creature you control:" and the other costs that change
/// the state of chosen permanents. A tap state is not a repeated part.
fn tap_state_part(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    (selections, tapped): (&[ir::CostObjectSelection], bool),
) -> Lowered<bool> {
    let payment = cost::tap_cost(lowering, part, selections, tapped)?;
    // The engine leaves the source out of an untap pool, which holds
    // creatures. A creature that pays {T} could untap itself next
    // (rule 601.2h).
    if !tapped && !activation.untaps_source && lowering.source_creature {
        let gap = if activation.taps_source {
            untap_gap(true)
        } else {
            NodeCapability::Slot("tap state cost")
        };
        return Err(lowering.refuse("CostPart", part, gap));
    }
    activation.additional_costs.push(payment);
    Ok(false)
}

/// A discard of the cost (rule 118.3). Whether the source was already put
/// somewhere.
fn discard_part(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    discard: (&ir::Expr, &ir::ObjectFilter, bool),
    allow_x: bool,
) -> Lowered<bool> {
    Ok(match discard {
        (ir::Expr::AnnouncedX, ir::ObjectFilter::Any, false) if allow_x => {
            activation
                .additional_costs
                .push(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::DiscardXCards(None),
                ));
            false
        }
        // "Discard this card": the cost moves the source out of the hand
        // (rule 118.3), which is where only a scoped ability can be
        // activated.
        (ir::Expr::Constant(1), ir::ObjectFilter::SameObject(ir::ObjectRef::Source), false) => {
            if lowering.zones != Some(vec![HAND]) {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Engine(
                        "discard of the source of an ability that works outside the hand",
                    ),
                ));
            }
            dispose(activation, ActivationSourceDisposition::Discard)
        }
        // "Discard two cards": one chosen-card payment for each card, which
        // the payment takes as one group of distinct hand cards.
        (ir::Expr::Constant(count), ir::ObjectFilter::Any, false) if *count > 1 => {
            let discards = u16::try_from(*count)
                .ok()
                .filter(|count| *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS);
            let Some(discards) = discards else {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Engine("a discard cost of more cards than one choice holds"),
                ));
            };
            chosen_discards(activation, discards)
        }
        (count, filter, random) => {
            let cost = cost::lower_discard(lowering, part, count, filter, random)?;
            activation.additional_costs.push(cost);
            false
        }
    })
}

/// One counter that the cost puts on the source.
fn source_counter(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    placements: &[ir::CounterPlacement],
) -> Lowered<bool> {
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind,
            amount: ir::Expr::Constant(1),
            selection: None,
        },
    ] = placements
    else {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Slot("source counter placement"),
        ));
    };
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
    {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Slot("source counter activation zone"),
        ));
    }
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    activation
        .additional_costs
        .push(AdditionalCostSpec::PutSourceCounters { counter, count: 1 });
    Ok(false)
}

/// Record where the cost puts the source. Whether the source was already
/// put somewhere.
fn dispose(activation: &mut NodeActivation, disposition: ActivationSourceDisposition) -> bool {
    std::mem::replace(&mut activation.source_disposition, disposition)
        != ActivationSourceDisposition::None
}

/// Add one chosen-card discard for each card. Like every additional cost,
/// these never take the source out of its zone.
fn chosen_discards(activation: &mut NodeActivation, count: u16) -> bool {
    activation.additional_costs.extend(std::iter::repeat_n(
        AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard),
        usize::from(count),
    ));
    false
}

/// Whether a cost selects only the ability's source.
fn source_only(selections: &[ir::CostObjectSelection]) -> bool {
    matches!(
        selections,
        [ir::CostObjectSelection {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        }]
    )
}

/// The cost that does something to the object which granted the ability:
/// "Sacrifice Deconstruction Hammer", "Unattach Leonin Bola", "Tap Fishing
/// Pole" or "Exile The Dominion Bracelet" (rule 602.2b).
fn granting_payment(part: &ir::CostPart) -> Option<crate::AdditionalCostExtension> {
    use crate::AdditionalCostExtension as Cost;
    let granter = |objects: &ir::ObjectSet| {
        matches!(objects, ir::ObjectSet::One(ir::ObjectRef::GrantingObject))
    };
    let named = |selections: &[ir::CostObjectSelection]| matches!(selections, [selection] if selection.choose.is_none() && granter(&selection.objects));
    if let ir::CostPart::Sacrifice {
        objects,
        choose: None,
    } = part
        && granter(objects)
    {
        Some(Cost::SacrificeGrantingObject)
    } else if let ir::CostPart::Unattach(ir::ObjectRef::GrantingObject) = part {
        Some(Cost::UnattachGrantingObject)
    } else if let ir::CostPart::ChangeTapState {
        selections,
        tapped: true,
        symbol: false,
    } = part
        && named(selections)
    {
        Some(Cost::TapGrantingObject)
    } else if let ir::CostPart::Move {
        selections,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
    } = part
        && named(selections)
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        Some(Cost::ExileGrantingObject)
    } else {
        None
    }
}
/// One mana symbol, or `None` for `{0}`. An X in an activation cost needs
/// the announced X, which this owner does not bind.
pub(super) fn lower_symbol(
    lowering: &mut Lowering,
    symbol: &ir::ManaSymbol,
) -> Lowered<Option<ManaSymbol>> {
    let kind = |lowering: &mut Lowering, color| vocabulary::mana_kind(lowering, color);
    let refuse = |lowering: &mut Lowering, slot| {
        Err(lowering.refuse("ManaSymbol", symbol, NodeCapability::Slot(slot)))
    };
    Ok(Some(match symbol {
        ir::ManaSymbol::Generic(0) => return Ok(None),
        ir::ManaSymbol::Generic(amount) => ManaSymbol::Generic(*amount),
        ir::ManaSymbol::Color(color) => ManaSymbol::Kind(kind(lowering, color)?),
        ir::ManaSymbol::Snow => ManaSymbol::Snow,
        ir::ManaSymbol::Hybrid(left, right) => {
            let (left, right) = (kind(lowering, left)?, kind(lowering, right)?);
            if left == right || left == ManaKind::Colorless || right == ManaKind::Colorless {
                return refuse(lowering, "hybrid symbol");
            }
            ManaSymbol::Hybrid(left, right)
        }
        ir::ManaSymbol::Phyrexian(colors) => match colors.as_slice() {
            [color] => ManaSymbol::Phyrexian(kind(lowering, color)?),
            _ => return refuse(lowering, "hybrid Phyrexian symbol"),
        },
        ir::ManaSymbol::MonocoloredHybrid(color) => match kind(lowering, color)? {
            ManaKind::Colorless => return refuse(lowering, "hybrid symbol"),
            kind @ (ManaKind::White
            | ManaKind::Blue
            | ManaKind::Black
            | ManaKind::Red
            | ManaKind::Green) => ManaSymbol::GenericHybrid(2, kind),
        },
        ir::ManaSymbol::X => {
            return Err(lowering.refuse(
                "ManaSymbol",
                symbol,
                NodeCapability::Engine("announced X in this cost"),
            ));
        }
        ir::ManaSymbol::Rainbow => {
            return Err(lowering.refuse(
                "ManaSymbol",
                symbol,
                NodeCapability::Engine("rainbow mana"),
            ));
        }
    }))
}

#[test]
fn waterbend_preserves_activation_symbols_and_payment_rules() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Waterbend {3}: This creature can't be blocked this turn.",
        "Waterbend {3}: This creature has base power and toughness 5/2 until end of turn.",
        "Waterbend {3}: Draw a card, then discard a card.",
        "Waterbend {2}{U}: Draw a card.",
    ] {
        let mut source = super::tests::probe_source("Creature", text);
        source.power = Some("2".into());
        source.toughness = Some("5".into());
        source.keywords = vec!["Waterbend".into()];
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        assert!(node.card.keywords.is_empty());
        let spec = &node.abilities[0].spec;
        assert_eq!(
            spec.activation.as_ref().unwrap().dynamic_mana_cost,
            Some(crate::ActivationManaCost::Waterbend),
        );
        assert!(spec.effects.is_empty());
    }
}

#[test]
fn waterbend_rejects_other_activation_costs_and_zones() {
    for symbols in [
        Vec::new(),
        vec![ir::ManaSymbol::X],
        vec![ir::ManaSymbol::Snow],
    ] {
        let part = ir::CostPart::Waterbend(symbols.clone());
        let mut lowering = Lowering::default();
        assert!(waterbend(&mut lowering, &mut empty(), &part, &symbols, false).is_err());
    }
    let symbols = vec![ir::ManaSymbol::Generic(2)];
    let part = ir::CostPart::Waterbend(symbols.clone());
    let mut lowering = Lowering::default();
    lowering.zones = Some(vec![HAND]);
    assert!(waterbend(&mut lowering, &mut empty(), &part, &symbols, false).is_err());
    let rows = super::tests::audit("Creature", "Waterbend {3}: Add {U}.");
    assert!(rows[0].lowered.is_none());
}

/// Paying minus X loyalty binds the chosen amount for the resolution (606.6).
pub(crate) fn loyalty_cost(expression: &ir::Expr) -> Option<vizier_content_magic::LoyaltyCost> {
    use ir::Expr;
    use vizier_content_magic::LoyaltyCost;
    if let Expr::Constant(delta) = expression {
        Some(LoyaltyCost::Fixed(*delta))
    } else if let Expr::Multiply(left, right) = expression
        && matches!(
            (left.as_ref(), right.as_ref()),
            (Expr::Constant(-1), Expr::AnnouncedX) | (Expr::AnnouncedX, Expr::Constant(-1))
        )
    {
        Some(LoyaltyCost::RemoveChosenX)
    } else {
        None
    }
}

/// The enchanted creature and its controller are read at activation.
pub(super) fn attached_cost_object(lowering: &Lowering, object: &ir::ObjectRef) -> bool {
    lowering.host_type() == Some(crate::PermanentType::Creature)
        && matches!(object,ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(),ir::ObjectRef::Source))
}

#[cfg(test)]
mod forecast_tests {
    use super::*;

    fn limits() -> ir::ActivationLimits {
        ir::ActivationLimits {
            once: false,
            once_each_turn: true,
            sorcery: false,
            condition: None,
            activators: None,
            keyword: Some(ir::ActivatedKeyword::Forecast),
            modifiers: vec![],
        }
    }

    fn reveal() -> ir::CostPart {
        ir::CostPart::Reveal {
            count: ir::Count::Exactly(ir::Expr::Constant(1)),
            filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            random: false,
        }
    }

    fn payment(part: ir::CostPart) -> ir::Cost {
        ir::Cost {
            parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)]), part],
        }
    }

    #[test]
    fn forecast_reveal_requires_its_keyword_hand_and_exact_operand() {
        let origin = ir::ActivationOrigin::Ordinary;
        let mut hand = Lowering::default();
        hand.zones = Some(vec![HAND]);
        let cost = payment(reveal());
        let lowered = lower_activation(&mut hand, &origin, &cost, &limits()).unwrap();
        assert!(!lowered.may_choose_cost_object());
        assert_eq!(
            lowered.additional_costs,
            vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ForecastReveal {
                    creature_word: false
                }
            )]
        );
        assert!(lower_activation(&mut Lowering::default(), &origin, &cost, &limits()).is_err());
        let mut no_keyword = limits();
        no_keyword.keyword = None;
        assert!(lower_activation(&mut hand, &origin, &cost, &no_keyword).is_err());
        for part in [
            ir::CostPart::Reveal {
                count: ir::Count::Exactly(ir::Expr::Constant(2)),
                filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                random: false,
            },
            ir::CostPart::Reveal {
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
                filter: ir::ObjectFilter::Any,
                random: false,
            },
            ir::CostPart::Reveal {
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
                filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                random: true,
            },
        ] {
            assert!(lower_activation(&mut hand, &origin, &payment(part), &limits()).is_err());
        }
        assert!(
            lower_activation(
                &mut hand,
                &origin,
                &ir::Cost {
                    parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(1)])]
                },
                &limits()
            )
            .is_err()
        );
        let mut invalid = limits();
        invalid.once_each_turn = false;
        assert!(lower_activation(&mut hand, &origin, &cost, &invalid).is_err());
    }
}

/// "Put a -1/-1 counter on a creature you control" is the payment of blight:
/// the payer puts the counters on one creature that they control.
pub(in crate::oracle_node) fn blight_by_counters(part: &ir::CostPart) -> Option<u16> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::CostPart::PutCounters(placements) = part else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ir::ObjectFilter::AllOf(filters),
                }),
            kind,
            amount: ir::Expr::Constant(amount),
            selection:
                Some(ir::SelectionChoice {
                    player: ir::PlayerRef::AbilityController,
                    count: ir::Count::Exactly(ir::Expr::Constant(1)),
                }),
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let own_creature = matches!(
        filters.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]
    );
    if !own_creature
        || vocabulary::resolved_counter(kind) != Some(crate::CounterKind::MinusOneMinusOne)
    {
        return None;
    }
    u16::try_from(*amount).ok().filter(|amount| *amount > 0)
}

#[path = "library_payment.rs"]
pub(super) mod library_payment;
// This payment plan stores one additional cost and pays the source disposition
// after it. Other orders or components cannot be represented by that plan.
fn canonical_blight_parts(parts: &[ir::CostPart]) -> bool {
    let mut index = 0;
    if let Some(ir::CostPart::Mana(symbols)) = parts.get(index) {
        if symbols.is_empty()
            || symbols
                .iter()
                .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        {
            return false;
        }
        index += 1;
    }
    if matches!(parts.get(index), Some(ir::CostPart::TapSymbol)) {
        index += 1;
    }
    if !parts.get(index).is_some_and(|part| {
        blight_by_counters(part).is_some()
            || matches!(
                part,
                ir::CostPart::Keyword {
                    action: ir::CostKeyword::Blight,
                    amount: Some(ir::Expr::Constant(_))
                }
            )
    }) {
        return false;
    }
    index += 1;
    if matches!(
        parts.get(index),
        Some(ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None
        })
    ) {
        index += 1;
    }
    index == parts.len()
}

fn canonical_evidence_parts(parts: &[ir::CostPart]) -> bool {
    let mut index = 0;
    if let Some(ir::CostPart::Mana(symbols)) = parts.get(index) {
        if symbols.is_empty()
            || symbols
                .iter()
                .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        {
            return false;
        }
        index += 1;
    }
    if matches!(parts.get(index), Some(ir::CostPart::TapSymbol)) {
        index += 1;
    }
    matches!(
        parts.get(index),
        Some(ir::CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount: Some(ir::Expr::Constant(_)),
        })
    ) && index + 1 == parts.len()
}

// X is fixed by the source counter count at announcement, independently of
// any later counter changes. The mana symbols retain each occurrence of X.
fn counter_defined_x(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
) -> Option<crate::CounterKind> {
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value:
                ir::Expr::CountCounters {
                    kind: Some(kind),
                    information: ir::Information::CurrentOrLastKnown,
                    recipients,
                },
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        return None;
    }
    vocabulary::counter_kind(lowering, kind).ok()
}

#[cfg(test)]
mod attached_tap_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use serde_json::json;

    fn cost() -> ir::Cost {
        serde_json::from_value(json!({"parts":[{"ChangeTapState":{
            "selections":[{"choose":null,"objects":{"kind":"One","args":{
                "kind":"AttachedTo","args":{"kind":"Source"}}}}],
            "symbol":false,"tapped":true}}]}))
        .unwrap()
    }

    fn limits() -> ir::ActivationLimits {
        serde_json::from_value(json!({"once":false,"once_each_turn":true,"sorcery":false,
            "activators":null,"keyword":null,"modifiers":[],"condition":{
                "kind":"ObjectMatches","args":{"object":{"kind":"AttachedTo","args":{"kind":"Source"}},
                "filter":{"kind":"AllOf","args":[{"kind":"Color","args":"White"},
                    {"kind":"Not","args":{"kind":"Tapped"}}]}}}})).unwrap()
    }

    #[test]
    fn attached_tap_payment_discharges_only_same_untapped_binding() {
        let origin = ir::ActivationOrigin::Ordinary;
        let lowered =
            lower_activation(&mut Lowering::default(), &origin, &cost(), &limits()).unwrap();
        assert_eq!(
            lowered.additional_costs,
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapAttachedPermanent
            )]
        );
        assert_eq!(lowered.tracking, ActivationTracking::OnceEachTurn);
        assert_eq!(
            lowered.conditions[0].value,
            crate::ActivationConditionValue::AttachedObjectIsWhite
        );
        let no_payment = ir::Cost {
            parts: vec![ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(0)])],
        };
        assert!(
            lower_activation(&mut Lowering::default(), &origin, &no_payment, &limits()).is_err()
        );
        let mut wrong = cost();
        if let ir::CostPart::ChangeTapState { tapped, .. } = &mut wrong.parts[0] {
            *tapped = false;
        }
        assert!(lower_activation(&mut Lowering::default(), &origin, &wrong, &limits()).is_err());
        let mut wrong = limits();
        wrong.condition = Some(ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Tapped)),
        });
        // A test of the source does not discharge the host's untapped test.
        let wrong = lower_activation(&mut Lowering::default(), &origin, &cost(), &wrong);
        assert!(!wrong.is_ok_and(|activation| {
            activation.conditions[0].value == crate::ActivationConditionValue::AttachedObjectIsWhite
        }));
    }

    #[test]
    fn attached_tap_printed_cards_compile_in_normal_mode() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let nature: crate::CardSource = serde_json::from_str(
            include_str!("../compiler_activated_aura_intrinsics_oracles.jsonl")
                .lines()
                .nth(1)
                .unwrap(),
        )
        .unwrap();
        let earth: crate::CardSource = serde_json::from_value(json!({
            "oracle_id":"91fbffd1-0886-45fa-bf3e-4c9864458431", "name":"Earthlore",
            "layout":"normal", "mana_cost":"{G}", "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant land you control\nTap enchanted land: Target blocking creature gets +1/+2 until end of turn. Activate only if enchanted land is untapped."
        })).unwrap();
        for source in [earth, nature] {
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{}: {result:?}", source.name);
            let node = result.unwrap();
            let ability = node
                .abilities
                .iter()
                .find(|ability| {
                    ability
                        .spec
                        .additional_costs
                        .contains(&AdditionalCostSpec::Extension(
                            crate::AdditionalCostExtension::TapAttachedPermanent,
                        ))
                })
                .unwrap();
            let activation = ability.spec.activation.as_ref().unwrap();
            assert!(!activation.taps_source);
            if source.name == "Nature's Chosen" {
                assert_eq!(activation.tracking, ActivationTracking::OnceEachTurn);
                assert_eq!(
                    activation.conditions[0].value,
                    crate::ActivationConditionValue::AttachedObjectIsWhite
                );
                assert!(node.abilities.iter().any(|ability| {
                    ability.spec.activation.as_ref().is_some_and(|activation| {
                        activation.timing == ActivationTiming::ControllerTurn
                            && activation.tracking == ActivationTracking::OnceEachTurn
                    })
                }));
            }
            assert_eq!(ability.spec.targets.len(), 1);
            assert!(!ability.program.operations.is_empty());
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
            crate::build_catalog(vec![node], &linked).unwrap();
        }
    }
}

#[cfg(test)]
mod evidence_activation_tests {
    use super::*;

    #[test]
    fn collect_evidence_activation_compiles_to_cost_and_draw_program() {
        use super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000e714", "name":"Evidence Witness",
            "layout":"normal", "mana_cost":"{1}{G}", "type_line":"Creature — Elf",
            "power":"2", "toughness":"2",
            "oracle_text":"{3}{G}, {T}, Collect evidence 4: Draw a card."
        }))
        .unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(
            ability.spec.additional_costs,
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CollectEvidence(
                    vizier_content_magic::EvidenceRequirement::Fixed(4)
                )
            )]
        );
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn fixed_collect_evidence_is_one_activation_payment() {
        let part = |amount| ir::CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount,
        };
        let cost = ir::Cost {
            parts: vec![
                ir::CostPart::Mana(vec![
                    ir::ManaSymbol::Generic(3),
                    ir::ManaSymbol::Color(ir::ManaColor::Green),
                ]),
                ir::CostPart::TapSymbol,
                part(Some(ir::Expr::Constant(4))),
            ],
        };
        let lowered = lower_cost(&mut Lowering::default(), &cost).unwrap();
        assert!(lowered.taps_source);
        assert_eq!(
            lowered.additional_costs,
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CollectEvidence(
                    vizier_content_magic::EvidenceRequirement::Fixed(4)
                )
            )]
        );
        for amount in [
            None,
            Some(ir::Expr::Constant(0)),
            Some(ir::Expr::Constant(-1)),
            Some(ir::Expr::AnnouncedX),
        ] {
            assert!(
                lower_cost(
                    &mut Lowering::default(),
                    &ir::Cost {
                        parts: vec![part(amount)]
                    }
                )
                .is_err()
            );
        }
        assert!(
            lower_cost(
                &mut Lowering::default(),
                &ir::Cost {
                    parts: vec![
                        part(Some(ir::Expr::Constant(4))),
                        part(Some(ir::Expr::Constant(4)))
                    ]
                }
            )
            .is_err()
        );
    }
}

fn has_variable_mana(activation: &NodeActivation) -> bool {
    activation
        .mana_cost
        .as_ref()
        .is_some_and(|mana| mana.symbols.contains(&crate::ManaSymbol::Variable))
}
