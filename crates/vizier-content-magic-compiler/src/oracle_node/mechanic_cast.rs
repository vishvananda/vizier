//! Owner of the mechanics that change how or from where a card is cast,
//! and of the abilities and face costs they declare.
//!
//! A casting mechanic compiles to what its rule defines: a trigger on the
//! stack or in a hidden zone, a static ability of the stack, a cost that the
//! card's face holds, or an ability activated from another zone. The face
//! costs the catalog reads belong to the declaration, which the card
//! compiler applies to the face (rules 601.2b, 118.9).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ContributionKind, DurationKind, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, RestrictionKind,
    ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use super::activation::{self, NodeActivation};
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::group::{GroupKind, NodeGroup, NodePart, PartRole, part, triggered};
use super::mechanic::Parameters;
use super::trigger;
use super::vocabulary;
use crate::{
    AbilityZone, ActivationTiming, EffectSpec, ManaCostExpr, ManaSymbol, SourceTapCondition,
    TriggerConditionSpec, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};

#[path = "nonmana_cost.rs"]
pub(crate) mod nonmana_cost;

const TYPE: &str = "Ability";

/// A face-local reference to an alternative casting procedure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlternativeCast {
    Blitz,
    Warp,
    Mutate,
}

/// A declaration bound by the face before the catalog is assembled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeDeclaration {
    AlternativeCast(AlternativeCast),
    GraveyardDiscardPermission(vizier_content_magic::GraveyardDiscard),
    Mutate(ManaCostExpr),
    MutateGraveyardPermission,
    /// The ordered non-backup abilities printed below this keyword (rule 702.165).
    Backup {
        amount: i64,
        abilities: Vec<NodeAbility>,
    },
    /// The optional promise recorded at casting (rule 702.174a).
    Gift(vizier_content_magic::GiftKind),
    /// A timing restriction checked as the spell is proposed.
    Restriction(crate::CardCastingRestriction),
    /// A limit applied to X on the following spell.
    Maximum(crate::VariableMaximum),
    ManaForX(crate::ManaKindSet),
    Definition(crate::VariableDefinition),
    /// Kicker is an optional additional cost (rule 702.33a): mana, or a
    /// payment component.
    Kicker(
        crate::KickerCost<ManaCostExpr>,
        Vec<crate::AdditionalCostSpec>,
    ),
    /// Splice onto a qualified spell for a fixed cost (rule 702.47a).
    Splice(
        crate::SpliceQualificationSpec,
        ManaCostExpr,
        Vec<crate::AdditionalCostSpec>,
    ),
    /// Buyback is an optional cost that returns the resolving spell (rule 702.27a).
    Buyback(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    /// Suspend exiles a card with time counters for this mana cost (rule 702.62a).
    Suspend {
        time_counters: u32,
        mana_cost: ManaCostExpr,
    },
    /// An escape cost must exile other cards from the player's graveyard.
    Escape {
        mana_cost: ManaCostExpr,
        exile_count: u16,
    },
    /// Mayhem without a printed alternative cost uses the spell's own cost.
    Mayhem(Option<ManaCostExpr>),
    Freerunning(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    Harmonize(ManaCostExpr),
    Prowl(ManaCostExpr),
    Sneak(ManaCostExpr),
    Spectacle(ManaCostExpr),
    Disturb(ManaCostExpr),
    /// Cast the back face for this alternative cost (rule 702.162).
    ConvertedCast(ManaCostExpr),
    Bestow(ManaCostExpr),
    /// Flashback: cast from the owner's graveyard for this mana cost and these
    /// other parts (rule 702.34a).
    Flashback(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    /// Beam me up: a graveyard cast of the flashback kind for this mana and
    /// the return of a creature. The keyword is not flashback.
    BeamMeUp(ManaCostExpr),
    /// Costs attached to the spell, including optional timing costs.
    AdditionalCosts(Vec<crate::AdditionalCostSpec>),
    TargetCountCost(crate::TargetCountCostIncreaseSpec),
    /// Madness: the cost to cast the card when it is discarded (rule
    /// 702.35a).
    Madness(ManaCostExpr),
    /// Evoke: an alternative cost (rule 702.74a).
    Evoke {
        mana: ManaCostExpr,
        exile_color: Option<crate::ManaColor>,
    },
    /// Miracle: the cost to cast the card as it is drawn (rule 702.94a).
    Miracle(ManaCostExpr),
    /// "Partner with": the other commander this card names (rule 702.124j).
    PartnerWith(String),
}

fn printed(abilities: Vec<NodeAbility>) -> Vec<NodePart> {
    abilities
        .into_iter()
        .map(|ability| part(ability, PartRole::Printed))
        .gather()
}

pub(super) fn cast(keyword: &'static str, abilities: Vec<NodeAbility>) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword,
        listed: false,
        declaration: None,
        parts: read_effects(keyword, printed(abilities)),
        catalog: None,
    }))
}

/// A casting mechanic whose keyword the face's keyword list names.
fn listed(keyword: &'static str, ability: NodeAbility) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword,
        listed: true,
        declaration: None,
        parts: read_effects(keyword, printed(vec![ability])),
        catalog: None,
    }))
}

pub(super) fn declared(
    keyword: &'static str,
    declaration: NodeDeclaration,
    abilities: Vec<NodeAbility>,
) -> NodeAbility {
    // Beam me up shares the face data of flashback, and the face's keyword
    // list tells the two apart.
    let listed = matches!(declaration, NodeDeclaration::BeamMeUp(_));
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword,
        listed,
        declaration: Some(declaration),
        parts: read_effects(keyword, printed(abilities)),
        catalog: None,
    }))
}

/// Refuse a mechanic that carries a parameter this lowering does not read.
fn bare(lowering: &mut Lowering, ability: &ir::Ability, parameters: Parameters<'_>) -> Lowered<()> {
    if parameters.cost.is_some() || parameters.amount.is_some() || parameters.filter.is_some() {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    }
    Ok(())
}

/// A trigger program that runs one action which suspends for a decision.
fn deciding_action(
    kind: ActionKind,
    item_bound: u16,
    capabilities: impl IntoIterator<Item = Capability>,
) -> Program {
    let mut emitter = Emitter::default();
    for capability in capabilities {
        emitter.require(capability);
    }
    let slot = emitter.continuation();
    emitter.push(Operation::ApplyAction {
        kind,
        inputs: Vec::new(),
        continuation_slot: Some(slot),
        item_bound,
    });
    emitter.finish(ProgramKind::TriggerResolution)
}

/// Cascade: when the spell is cast, its controller exiles cards from the
/// top of their library until a nonland card with lesser mana value, and may
/// cast it free (rule 702.85a).
pub(super) fn cascade(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    Ok(cast("Cascade", vec![cascade_trigger()]))
}

/// The triggered ability of cascade (rule 702.85a). It is printed on the
/// spell, or a spell gains it from the ability that links it.
fn cascade_trigger() -> NodeAbility {
    let mut spec = trigger::spec(TriggerEventKind::SpellCast, TriggerSubject::Source);
    spec.controller_scope = TriggerControllerScope::SourceController;
    let program = deciding_action(
        ActionKind::Cascade,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        [
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::Cascade),
        ],
    );
    triggered(spec, vec![AbilityZone::Stack], program)
}

/// The permanents that an affinity counts (rule 702.41a).
pub(super) fn affinity_quality(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<crate::AffinityQuality> {
    if let ir::ObjectFilter::CardType(kind) = filter {
        return vocabulary::permanent_type(kind)
            .map(crate::AffinityQuality::PermanentType)
            .ok_or_else(|| {
                lowering.refuse(
                    "CardType",
                    kind,
                    NodeCapability::Engine("affinity that tests each permanent with a predicate"),
                )
            });
    }
    if let ir::ObjectFilter::Token = filter {
        return Ok(crate::AffinityQuality::Tokens);
    }
    if let ir::ObjectFilter::Subtype(kind) = filter {
        // Rule 702.41a counts permanents with any printed subtype.
        let name = vocabulary::permanent_subtype_name(kind);
        return name
            .map(|name| crate::AffinityQuality::Subtype(name.to_owned()))
            .ok_or_else(|| {
                lowering.refuse(
                    "SubType",
                    kind,
                    NodeCapability::Engine("affinity that tests each permanent with a predicate"),
                )
            });
    }
    Err(lowering.refuse(
        "ObjectFilter",
        filter,
        NodeCapability::Engine("affinity that tests each permanent with a predicate"),
    ))
}

/// Affinity reduces a spell's generic cost for each controlled permanent of
/// its stated quality (rule 702.41a). The catalog reads the same quality
/// that the emitted restriction reads.
pub(super) fn affinity(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: None,
        amount: None,
        filter: Some(filter),
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("affinity parameter")));
    };
    // An affinity for any other permanent is the counted cost reduction that
    // its reminder text states (rule 702.41a).
    if !matches!(
        filter,
        ir::ObjectFilter::CardType(_) | ir::ObjectFilter::Token | ir::ObjectFilter::Subtype(_)
    ) {
        let mut counted = super::casting::reduced_for_each_controlled(lowering, ability, filter)?;
        if let NodeAbility::Group(group) = &mut counted {
            group.kind = GroupKind::Cast;
            group.keyword = "Affinity";
            group.listed = true;
        }
        return Ok(counted);
    }
    let quality = lowering.field("filter", |lowering| affinity_quality(lowering, filter))?;
    let program = match &quality {
        crate::AffinityQuality::PermanentType(kind) => restriction(
            RestrictionKind::AffinityForPermanentType,
            &[i64::from(kind.runtime_bit())],
        ),
        crate::AffinityQuality::Tokens => restriction(RestrictionKind::AffinityForTokens, &[]),
        crate::AffinityQuality::Subtype(name) => {
            let mut emitter = Emitter::default();
            emitter.require(Capability::CostCalculation);
            let subtype = emitter.register(ValueType::Subtype);
            emitter.push(Operation::ConstSubtype {
                out: subtype,
                value: name.clone(),
            });
            emitter.push(Operation::EmitRestriction {
                kind: RestrictionKind::AffinityForSubtype,
                inputs: vec![subtype],
            });
            emitter.finish(ProgramKind::ContinuousContribution)
        }
    };
    let static_ability = NodeAbility::Static(super::static_ability::NodeStatic {
        contribution: None,
        grant: None,
        effects: Vec::new(),
        program,
        zones: None,
        additional_costs: Vec::new(),
        event_body: None,
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Affinity",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(
            static_ability,
            "static.affinity",
            "cost.reduction.affinity",
        )],
        catalog: None,
    })))
}

/// Whether the card has splice.
pub(super) fn splices(abilities: &[ir::Ability]) -> bool {
    abilities.iter().any(|ability| {
        let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
            ability.as_ref()
        } else {
            ability
        };
        matches!(
            ability,
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::SpliceOnto,
                ..
            }
        )
    })
}

/// Splice adds this card's spell text to a qualified spell (rule 702.47a).
pub(super) fn splice(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: Some(filter),
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("splice parameters")));
    };
    let qualification = if matches!(filter, ir::ObjectFilter::Subtype(SubType::Arcane)) {
        crate::SpliceQualificationSpec::Subtype("Arcane".to_owned())
    } else {
        let alternatives = if let ir::ObjectFilter::AnyOf(filters) = filter {
            filters.as_slice()
        } else {
            std::slice::from_ref(filter)
        };
        let mut types = Vec::new();
        for alternative in alternatives {
            let name = if let ir::ObjectFilter::CardType(kind) = alternative {
                if let oracle_ir_grammar::model::mtg_types::CardType::Instant = kind {
                    "Instant"
                } else if let oracle_ir_grammar::model::mtg_types::CardType::Sorcery = kind {
                    "Sorcery"
                } else {
                    return Err(lowering.refuse(
                        TYPE,
                        ability,
                        NodeCapability::Slot("splice qualification"),
                    ));
                }
            } else {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("splice qualification"),
                ));
            };
            if types.iter().any(|existing| existing == name) {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("splice qualification"),
                ));
            }
            types.push(name.to_owned());
        }
        if types.is_empty() {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("splice qualification"),
            ));
        }
        crate::SpliceQualificationSpec::CardTypes(types)
    };
    let (mana, additional_costs) = nonmana_cost::splice(lowering, cost)?;
    // Restrict admission to payments supported by the splice contract.
    if additional_costs.iter().any(|cost| {
        !matches!(
            cost,
            crate::AdditionalCostSpec::Sacrifice(_)
                | crate::AdditionalCostSpec::GainLife { .. }
                | crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::SacrificePermanents { .. }
                        | crate::AdditionalCostExtension::ReturnPermanentsToHand { .. }
                        | crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { .. }
                        | crate::AdditionalCostExtension::TapPermanentCount { .. }
                )
                | crate::AdditionalCostSpec::Exhaust(_)
        )
    }) {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("splice payment")));
    }
    Ok(declared(
        "Splice",
        NodeDeclaration::Splice(qualification, mana, additional_costs),
        Vec::new(),
    ))
}

/// Buyback is an optional cost paid while casting the spell (rule 702.27a).
pub(super) fn buyback(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("buyback parameters")));
    };
    // Payment appends the face's buyback components to the cast, so any list
    // that one payment fills is admitted (`append_buyback_costs`).
    let (mana, additional_costs) = nonmana_cost::lower(lowering, cost)?;
    Ok(declared(
        "Buyback",
        NodeDeclaration::Buyback(mana, additional_costs),
        Vec::new(),
    ))
}

/// At the beginning of its owner's upkeep, a suspended card loses a time
/// counter (rule 702.62a). `zone` is where the ability is printed: a card
/// that gains suspend does not print it.
pub(super) fn suspend_upkeep(zone: AbilityZone) -> NodeAbility {
    let mut spec = trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    spec.step = Some(TriggerStep::Upkeep);
    spec.controller_scope = TriggerControllerScope::SourceController;
    spec.source_tap_condition = SourceTapCondition::Any;
    let mut emitter = Emitter::default();
    let source = emitter.parameter(ValueType::Target);
    let amount = emitter.constant(-1);
    let counter = emitter.constant(vizier_rules::CounterKind::Time.runtime_tag());
    emitter.require(Capability::CounterChangeProposal);
    emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::CounterChange,
        inputs: vec![source, counter, amount],
    });
    triggered(
        spec,
        vec![zone],
        emitter.finish(ProgramKind::TriggerResolution),
    )
}

/// Suspend exiles a card from hand with time counters; its upkeep trigger
/// removes one while it remains suspended (rules 702.62a and 702.62b).
pub(super) fn suspend(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: Some(ir::Expr::Constant(count)),
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("suspend parameters")));
    };
    let Some(time_counters) = u32::try_from(*count).ok().filter(|count| *count > 0) else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("suspend count")));
    };
    let mana_cost = suspend_cost(lowering, ability, cost)?;
    if mana_cost.symbols.contains(&ManaSymbol::Variable) {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("suspend count")));
    }
    Ok(suspend_group(time_counters, mana_cost))
}

/// A keyword with a printed restriction. "Suspend X" with "X can't be 0" is
/// the one that has an owner: the action announces X, pays it and exiles the
/// card with that many time counters (rules 107.3a and 702.62a). Zero counters
/// in the declaration stand for that X.
pub(super) fn modified(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    keyword: &ir::Ability,
    modifier: &ir::Operand,
) -> Lowered<NodeAbility> {
    let nonzero = matches!(modifier, ir::Operand::Term { family, form, operands }
        if family == "ActivateModifier" && form == "XCantBeZero" && operands.is_empty());
    if let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Flashback,
        cost: Some(cost),
        amount: None,
        filter: None,
    } = keyword
        && let Some(value) = x_reduction(modifier)
    {
        return super::casting::reduced_flashback(lowering, ability, cost, value);
    }
    if nonzero
        && let ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Suspend,
            cost: Some(cost),
            amount: Some(ir::Expr::AnnouncedX),
            filter: None,
        } = keyword
    {
        let mana_cost = suspend_cost(lowering, ability, cost)?;
        if mana_cost.symbols.contains(&ManaSymbol::Variable) {
            return Ok(suspend_group(0, mana_cost));
        }
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Engine("keyword with an added condition"),
    ))
}

/// "This spell costs {X} less to cast this way, where X is <value>": the
/// value of X.
fn x_reduction(modifier: &ir::Operand) -> Option<&ir::Expr> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = modifier
    else {
        return None;
    };
    let [ir::Operand::List(symbols), ir::Operand::Number(value)] = operands.as_slice() else {
        return None;
    };
    (family == "CastModifier"
        && form == "ReduceCostX"
        && matches!(symbols.as_slice(), [ir::Operand::Vocabulary { family, form }]
            if family == "CostReductionSymbolX" && form == "CostReduceX"))
    .then_some(value)
}

fn suspend_cost(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
) -> Lowered<ManaCostExpr> {
    declared_cost(
        lowering,
        ability,
        Parameters {
            cost: Some(cost),
            amount: None,
            filter: None,
        },
    )
}

fn suspend_group(time_counters: u32, mana_cost: ManaCostExpr) -> NodeAbility {
    let ability = suspend_upkeep(AbilityZone::Exile);
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Suspend",
        listed: false,
        declaration: Some(NodeDeclaration::Suspend {
            time_counters,
            mana_cost,
        }),
        parts: vec![NodePart::new(
            ability,
            "keyword.suspend_mana",
            "casting.suspend",
        )],
        catalog: None,
    }))
}

/// Rebound: a spell cast from hand is exiled as it resolves, and its
/// controller may cast it from exile at the next upkeep (rule 702.88a). The
/// ability on the stack supplies the delayed trigger's program; only a
/// resolving spell arms it, never the upkeep step.
pub(super) fn rebound(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let mut spec = trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    spec.step = Some(TriggerStep::Upkeep);
    spec.controller_scope = TriggerControllerScope::SourceController;
    spec.source_tap_condition = SourceTapCondition::Any;
    let program = deciding_action(
        ActionKind::ReboundChoice,
        1,
        [
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ReboundChoice),
        ],
    );
    Ok(cast(
        "Rebound",
        vec![triggered(spec, vec![AbilityZone::Stack], program)],
    ))
}

/// Madness: a discarded card goes to exile instead, and its owner may cast
/// it for its madness cost or put it into the graveyard (rule 702.35a).
pub(super) fn madness(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let cost = declared_cost(lowering, ability, parameters)?;
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.from_zone = Some(AbilityZone::Hand);
    spec.to_zone = Some(AbilityZone::Exile);
    spec.zone_change_reason = crate::ZoneChangeReasonFilter::Discard;
    let program = deciding_action(
        ActionKind::MadnessChoice,
        1,
        [
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MadnessChoice),
        ],
    );
    Ok(declared(
        "Madness",
        NodeDeclaration::Madness(cost),
        vec![triggered(spec, vec![AbilityZone::Hand], program)],
    ))
}

/// Evoke can replace the mana payment with one card of a specified
/// color from the controller's hand (rules 118.9 and 702.74a).
fn evoke_exile(parameters: &Parameters<'_>) -> Option<crate::ManaColor> {
    if parameters.filter.is_some() || parameters.amount.is_some() {
        return None;
    }
    let [
        ir::CostPart::Move {
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
            selections,
        },
    ] = parameters.cost?.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects:
                ir::ObjectSet::Zone {
                    scope:
                        ir::ZoneScope::Players {
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                            zone: ir::EventZone::Hand,
                        },
                    kind: ir::ObjectKind::Card,
                    filter: ir::ObjectFilter::Color(color),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    if !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    vocabulary::fixed_color(color).filter(|color| *color != crate::ManaColor::Colorless)
}

/// Evoke: the spell may be cast for its evoke cost, and a permanent cast
/// that way is sacrificed when it enters (rule 702.74a).
pub(super) fn evoke(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let exile_color = evoke_exile(&parameters);
    let mana = if exile_color.is_some() {
        ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(0)],
        }
    } else {
        // The payment takes `evoke_additional_costs` as a list, but
        // `catalog_builder_evoke::add` fills it from an exiled card's colour
        // alone, and `evoke_render` prints no other form.
        if let Some(cost) = parameters.cost
            && cost.parts.len() > 1
        {
            return Err(lowering.refuse(
                "Cost",
                cost,
                NodeCapability::Engine("an evoke cost of mana and another part"),
            ));
        }
        declared_cost(lowering, ability, parameters)?
    };
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.to_zone = Some(AbilityZone::Battlefield);
    spec.intervening_condition = Some(TriggerConditionSpec::SourceWasEvoked);
    // The source permanent must still be on the battlefield under its
    // controller's control as the trigger resolves (rule 400.7).
    let mut emitter = Emitter::default();
    let source = emitter.target(ValueType::Target);
    emitter.require(Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target: source,
        target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
    });
    emitter.require(Capability::CoreAction(ActionKind::SacrificeObject));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::SacrificeObject,
        inputs: vec![source],
        continuation_slot: None,
        item_bound: 1,
    });
    let program = emitter.finish(ProgramKind::TriggerResolution);
    Ok(declared(
        "Evoke",
        NodeDeclaration::Evoke { mana, exile_color },
        vec![triggered(spec, vec![AbilityZone::Battlefield], program)],
    ))
}

/// A continuous contribution that emits one restriction over constants.
pub(super) fn restriction(kind: RestrictionKind, values: &[i64]) -> Program {
    let mut emitter = Emitter::default();
    if let Some(capability) = kind.required_capability() {
        emitter.require(capability);
    }
    let inputs = values
        .iter()
        .map(|value| emitter.constant(*value))
        .collect();
    emitter.push(Operation::EmitRestriction { kind, inputs });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// A bestowed spell is an Aura with enchant creature (rule 702.103).
pub(super) fn bestow_host() -> ir::EnchantHosts {
    ir::EnchantHosts::Permanents(ir::ObjectFilter::CardType(
        oracle_ir_grammar::model::mtg_types::CardType::Creature,
    ))
}

pub(super) fn bestow(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let cost = declared_cost(lowering, ability, parameters)?;
    let enchant = super::frame::lower_enchant(lowering, &bestow_host())?;
    Ok(declared(
        "Bestow",
        NodeDeclaration::Bestow(cost),
        vec![NodeAbility::Enchant(enchant)],
    ))
}

/// These abilities change the casting procedure on the face. They
/// have no resolution program of their own (rules 118.9 and 601.2b).
pub(super) fn alternative(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    keyword: &'static str,
    declaration: fn(ManaCostExpr) -> NodeDeclaration,
) -> Lowered<NodeAbility> {
    let mana = declared_cost(lowering, ability, parameters)?;
    Ok(declared(keyword, declaration(mana), Vec::new()))
}

/// A return in place of the mana cost uses the same controlled-permanent
/// predicate and payment as a fixed return on an activation (rule 118.9).
pub(super) fn freerunning(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    if let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
        && let [
            part @ ir::CostPart::Move {
                selections,
                destination: destination @ ir::MovementDestination::OwnersHand(_),
            },
        ] = cost.parts.as_slice()
    {
        let returned = lowering.field("cost", |lowering| {
            super::cost::controlled_move(lowering, part, selections, destination, true)
        })?;
        return Ok(declared(
            "Freerunning",
            NodeDeclaration::Freerunning(
                ManaCostExpr {
                    symbols: Vec::new(),
                },
                vec![returned],
            ),
            Vec::new(),
        ));
    }
    alternative(lowering, ability, parameters, "Freerunning", |mana| {
        NodeDeclaration::Freerunning(mana, Vec::new())
    })
}

pub(super) fn basic_mayhem(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    Ok(declared(
        "Mayhem",
        NodeDeclaration::Mayhem(None),
        Vec::new(),
    ))
}

pub(super) fn escape(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("escape parameters")));
    };
    let [
        ir::CostPart::Mana(symbols),
        ir::CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    else {
        // A granted escape copies the card's mana cost. Otherwise the face
        // holds mana and one count of other graveyard cards
        // (`EscapeDefinition`).
        let gap = match cost.parts.first() {
            Some(part @ ir::CostPart::ManaCostOf(_)) => super::cost_gaps::printed(part),
            Some(_) | None => NodeCapability::Engine(
                "an escape cost beyond mana and a fixed number of graveyard cards",
            ),
        };
        return Err(lowering.refuse("Cost", cost, gap));
    };
    let mana_cost = declared_mana(lowering, cost, symbols)?;
    let Some((ir::ObjectFilter::Not(excluded), exile_count)) =
        super::cost::graveyard_exile(selections, destination)
    else {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Slot("escape graveyard selection"),
        ));
    };
    if !matches!(
        excluded.as_ref(),
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
    ) {
        return Err(lowering.refuse(
            "ObjectFilter",
            excluded,
            NodeCapability::Slot("escape source exclusion"),
        ));
    }
    Ok(declared(
        "Escape",
        NodeDeclaration::Escape {
            mana_cost,
            exile_count,
        },
        Vec::new(),
    ))
}

/// The mana cost a mechanic declares: one mana part, which a face holds
/// (rule 118.9).
pub(super) fn declared_cost(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<ManaCostExpr> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return Err(lowering.refuse("Cost", cost, super::cost_gaps::declared(cost)));
    };
    declared_mana(lowering, cost, symbols)
}

pub(super) fn declared_mana(
    lowering: &mut Lowering,
    cost: &ir::Cost,
    symbols: &[ir::ManaSymbol],
) -> Lowered<ManaCostExpr> {
    if symbols.is_empty() {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("declared cost")));
    }
    let symbols = lowering.each("Mana", symbols, |lowering, symbol| {
        mana_symbol(lowering, symbol)
    })?;
    Ok(ManaCostExpr { symbols })
}

pub(super) fn mana_symbol(lowering: &mut Lowering, symbol: &ir::ManaSymbol) -> Lowered<ManaSymbol> {
    use crate::ManaKind;
    let refuse = |lowering: &mut Lowering, slot| {
        Err(lowering.refuse("ManaSymbol", symbol, NodeCapability::Slot(slot)))
    };
    Ok(match symbol {
        ir::ManaSymbol::Generic(amount) => ManaSymbol::Generic(*amount),
        ir::ManaSymbol::Color(color) => ManaSymbol::Kind(vocabulary::mana_kind(lowering, color)?),
        ir::ManaSymbol::Snow => ManaSymbol::Snow,
        ir::ManaSymbol::X => ManaSymbol::Variable,
        ir::ManaSymbol::Hybrid(left, right) => {
            let left = vocabulary::mana_kind(lowering, left)?;
            let right = vocabulary::mana_kind(lowering, right)?;
            if left == right || left == ManaKind::Colorless || right == ManaKind::Colorless {
                return refuse(lowering, "hybrid symbol");
            }
            ManaSymbol::Hybrid(left, right)
        }
        ir::ManaSymbol::Phyrexian(colors) => match colors.as_slice() {
            [color] => ManaSymbol::Phyrexian(vocabulary::mana_kind(lowering, color)?),
            _ => return refuse(lowering, "hybrid Phyrexian symbol"),
        },
        ir::ManaSymbol::MonocoloredHybrid(color) => match vocabulary::mana_kind(lowering, color)? {
            ManaKind::Colorless => return refuse(lowering, "hybrid symbol"),
            kind @ (ManaKind::White
            | ManaKind::Blue
            | ManaKind::Black
            | ManaKind::Red
            | ManaKind::Green) => ManaSymbol::GenericHybrid(2, kind),
        },
        ir::ManaSymbol::Rainbow => return refuse(lowering, "rainbow symbol"),
    })
}

/// An ability activated from `zones` that pays `activation` and runs
/// `body`.
fn activated(activation: NodeActivation, body: NodeBody) -> NodeAbility {
    NodeAbility::Activated(NodeActivated {
        equip: false,
        activation,
        body,
        mana_ability: false,
        keyword: None,
    })
}

/// The cost of an alternative cost or special action a keyword declares: one
/// mana part (rule 118.9). A cost of {0} reads as no mana for supported
/// keywords, and is refused for the others.
/// The engine procedure that pays a declared cost. It names the components
/// that procedure reads, so a component that nothing pays is refused.
#[derive(Debug, Clone, Copy)]
enum PaidBy {
    /// The activation procedure pays each component it lowers (rule 602.2b).
    Activation,
    /// `additional_costs_for_subject` adds the components to the cast.
    Cast,
    /// The named function reads mana and one constant life payment.
    ManaAndLife(&'static str),
    /// The named function reads mana only.
    Mana(&'static str),
}

/// A declared cost is one list of payment components (rules 118.8 and
/// 118.9). The activation cost owner lowers the list, and the keyword gives
/// it to its payment procedure.
fn mana_activation(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    zones: Option<Vec<AbilityZone>>,
    timing: ActivationTiming,
    keyword: &str,
    paid_by: PaidBy,
) -> Lowered<NodeActivation> {
    let Parameters {
        cost: Some(cost),
        amount: None,
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    if cost.parts.is_empty() {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("declared cost")));
    }
    let symbols = cost.parts.iter().find_map(|part| {
        if let ir::CostPart::Mana(symbols) = part {
            Some(symbols.as_slice())
        } else {
            None
        }
    });
    if symbols.is_some_and(<[ir::ManaSymbol]>::is_empty)
        || (keyword == "Warp"
            && symbols
                .is_some_and(|symbols| symbols.iter().any(|s| matches!(s, ir::ManaSymbol::X))))
    {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("declared cost")));
    }
    // These keyword payment procedures bind the variable in the cost.
    // The resolution program does not consume a separate X parameter.
    let allow_x = matches!(
        keyword,
        "Web-slinging" | "Blitz" | "Disguise" | "Emerge" | "Megamorph" | "Morph" | "Surge"
    );
    let mut activation = lowering.field("cost", |lowering| {
        activation::cost_with_variable_mana(lowering, cost, allow_x, false, false)
    })?;
    require_paid(lowering, cost, &activation, paid_by)?;
    activation.zones = zones;
    activation.timing = timing;
    // Keep a cost of {0} as one generic symbol for these keywords;
    // the remaining keywords read it as no mana.
    if matches!(symbols, Some([ir::ManaSymbol::Generic(0)]))
        && !matches!(keyword, "Foretell" | "Unearth" | "Warp" | "Miracle")
    {
        activation.mana_cost = Some(ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(0)],
        });
    }
    Ok(activation)
}

/// A component that the payment procedure does not read would be free.
fn require_paid(
    lowering: &mut Lowering,
    cost: &ir::Cost,
    activation: &NodeActivation,
    paid_by: PaidBy,
) -> Lowered<()> {
    // A declared cost names no part of the source: the source is the card or
    // the face-down permanent that the mechanic itself moves or turns over.
    if activation.taps_source
        || activation.untaps_source
        || activation.source_disposition != crate::ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || activation.loyalty_cost.is_some()
    {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("declared source cost")));
    }
    // Every casting procedure starts from a mana cost.
    if activation.mana_cost.is_none() && !matches!(paid_by, PaidBy::Activation) {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("declared mana cost")));
    }
    let missing = match paid_by {
        PaidBy::Activation | PaidBy::Cast => None,
        PaidBy::ManaAndLife(function) => (!matches!(
            activation.additional_costs.as_slice(),
            [] | [crate::AdditionalCostSpec::PayLife(
                crate::NumberExpr::Constant(_)
            )]
        ))
        .then_some(function),
        PaidBy::Mana(function) => (!activation.additional_costs.is_empty()).then_some(function),
    };
    match missing {
        Some(function) => Err(lowering.refuse("Cost", cost, NodeCapability::Slot(function))),
        None => Ok(()),
    }
}

/// Rule 702.188. The hand action supplies a mana cost and requires
/// returning exactly one tapped creature as part of casting the spell.
pub(super) fn web_slinging(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Web-slinging",
        PaidBy::Mana("declared cost component beside the web-slinging return"),
    )?;
    activation
        .additional_costs
        .push(crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ReturnPermanentsToHand {
                predicate: crate::TargetSpecPredicate::TappedCreature,
                count: crate::NumberExpr::Constant(1),
            },
        ));
    let body = NodeBody::from_program(Emitter::default().finish(ProgramKind::Resolution));
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        // The alternative-cost action carries the keyword. The finished
        // face removes the redundant keyword flag.
        keyword: "Web-slinging",
        listed: false,
        declaration: None,
        parts: vec![NodePart::new(
            activated(activation, body),
            "keyword.tapped_creature_return_cost",
            "web-slinging",
        )],
        catalog: None,
    })))
}

/// A keyword whose ability announces nothing and only declares its cost,
/// activated from `zones`.
fn listed_activation(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    keyword: &'static str,
    zones: Option<Vec<AbilityZone>>,
    paid_by: PaidBy,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        zones,
        ActivationTiming::Any,
        keyword,
        paid_by,
    )?;
    let emitter = Emitter::default();
    Ok(listed(
        keyword,
        activated(
            activation,
            NodeBody::from_program(emitter.finish(ProgramKind::Resolution)),
        ),
    ))
}

/// Foretell records the printed cost for the special action and later cast
/// (rule 702.143a). The engine owns both permissions and timing.
pub(super) fn foretell(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        None,
        ActivationTiming::Any,
        "Foretell",
        PaidBy::Mana("declared cost component not paid by foretell::cost_id"),
    )?;
    let program = Emitter::default().finish(ProgramKind::Resolution);
    let node = activated(activation, NodeBody::from_program(program));
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Foretell",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(node, "keyword.foretell", "foretell")],
        catalog: None,
    })))
}

/// Split second restricts casting spells and activating nonmana abilities
/// while the spell is on the stack (rule 702.61a).
pub(super) fn split_second(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let node = NodeAbility::Static(super::static_ability::NodeStatic {
        contribution: None,
        grant: None,
        effects: Vec::new(),
        program: restriction(RestrictionKind::SplitSecond, &[]),
        zones: Some(vec![AbilityZone::Stack]),
        additional_costs: Vec::new(),
        event_body: None,
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Split second",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(
            node,
            "static.split_second",
            "casting.split_second",
        )],
        catalog: None,
    })))
}

/// Morph: the card may be cast face down for {3}, and turned face up for its
/// morph cost (rule 702.37a).
pub(super) fn morph(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    listed_activation(
        lowering,
        ability,
        parameters,
        "Morph",
        None,
        PaidBy::Activation,
    )
}

/// Surge: the spell may be cast for its surge cost if its controller or a
/// teammate has cast another spell this turn (rule 702.117a).
pub(super) fn surge(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Surge",
        PaidBy::Cast,
    )?;
    let emitter = Emitter::default();
    Ok(cast(
        "Surge",
        vec![activated(
            activation,
            NodeBody::from_program(emitter.finish(ProgramKind::Resolution)),
        )],
    ))
}

/// Rule 702.176a: impending N is an alternative cost, the N time counters
/// that the permanent cast for it enters with, and the end step trigger that
/// removes one. The elected ability states N as its program's one constant;
/// the engine reads it and applies the type change.
pub(super) fn impending(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost,
        amount: Some(ir::Expr::Constant(count)),
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword parameter")));
    };
    if *count <= 0 {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("keyword amount")));
    }
    let activation = mana_activation(
        lowering,
        ability,
        Parameters {
            cost,
            amount: None,
            filter: None,
        },
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Impending",
        PaidBy::Cast,
    )?;
    let mut emitter = Emitter::default();
    emitter.constant(*count);
    let election = activated(
        activation,
        NodeBody::from_program(emitter.finish(ProgramKind::Resolution)),
    );
    let mut end_step = trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    end_step.step = Some(TriggerStep::End);
    end_step.controller_scope = TriggerControllerScope::SourceController;
    end_step.intervening_condition = Some(TriggerConditionSpec::SourceImpending);
    let removal = triggered(
        end_step,
        vec![AbilityZone::Battlefield],
        super::mechanic_trigger::change_counter(crate::CounterKind::Time, -1),
    );
    // Both parts are the printed keyword, so the catalog names both for it.
    Ok(cast("Impending", vec![election, removal]))
}

/// A body that turns the source face up (rule 702.37e).
fn turn_face_up(kind: ActionKind) -> NodeBody {
    let mut emitter = Emitter::default();
    let source = emitter.target(ValueType::Target);
    emitter.require(Capability::TargetValidation);
    emitter.push(Operation::ValidateTarget {
        target: source,
        target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
    });
    emitter.require(Capability::CoreAction(kind));
    emitter.push(Operation::ApplyAction {
        kind,
        inputs: vec![source],
        continuation_slot: None,
        item_bound: 1,
    });
    NodeBody::from_program(emitter.finish(ProgramKind::Resolution))
}

/// Megamorph: morph that puts a +1/+1 counter on the permanent as it turns
/// face up (rule 702.37b).
pub(super) fn megamorph(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        None,
        ActivationTiming::Any,
        "Megamorph",
        PaidBy::Activation,
    )?;
    Ok(listed(
        "Megamorph",
        activated(
            activation,
            turn_face_up(ActionKind::TurnSourceFaceUpWithPlusOneCounter),
        ),
    ))
}

/// Disguise: morph with ward {2} while face down. A face-down permanent
/// that becomes the target of an opponent's spell or ability is countered
/// by the ward the rule gives it (rule 702.168a).
pub(super) fn disguise(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        None,
        ActivationTiming::Any,
        "Disguise",
        PaidBy::Activation,
    )?;
    let trigger = face_down_ward();
    Ok(parts(
        "Disguise",
        true,
        vec![
            part(
                activated(activation, turn_face_up(ActionKind::TurnSourceFaceUp)),
                PartRole::Printed,
            ),
            part(trigger, PartRole::Internal),
        ],
    ))
}

/// A casting mechanic of several parts.
fn parts(keyword: &'static str, listed: bool, parts: Vec<NodePart>) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword,
        listed,
        declaration: None,
        parts: read_effects(keyword, parts),
        catalog: None,
    }))
}

/// Plot: a special action that exiles the card from hand for its plot cost,
/// to be cast later without paying its mana cost as a sorcery (rule
/// 702.170a).
pub(super) fn plot(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Sorcery,
        "Plot",
        PaidBy::Mana("declared cost component not paid by the plot special action"),
    )?;
    let mut emitter = Emitter::default();
    let player = emitter.parameter(ValueType::Player);
    let card = emitter.parameter(ValueType::Target);
    emitter.require(Capability::ZoneMoveProposal);
    emitter.require(Capability::CoreAction(ActionKind::PlotCard));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::PlotCard,
        inputs: vec![card, player],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(cast(
        "Plot",
        vec![activated(
            activation,
            NodeBody::from_program(emitter.finish(ProgramKind::Resolution)),
        )],
    ))
}

/// Ninjutsu: return an unblocked attacker you control to hand, then put this
/// card onto the battlefield tapped and attacking the same player or
/// planeswalker (rule 702.49a). Commander ninjutsu also works from the
/// command zone (rule 702.49d).
pub(super) fn ninjutsu(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    commander: bool,
) -> Lowered<NodeAbility> {
    let (keyword, zones) = if commander {
        (
            "Commander ninjutsu",
            vec![AbilityZone::Hand, AbilityZone::Command],
        )
    } else {
        ("Ninjutsu", vec![AbilityZone::Hand])
    };
    let mut activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(zones),
        ActivationTiming::Any,
        keyword,
        PaidBy::Mana("declared cost component not paid by ninjutsu_cost_matches"),
    )?;
    // The cost reveals this card and returns the unblocked attacker.
    activation.additional_costs = vec![crate::AdditionalCostSpec::Extension(
        crate::AdditionalCostExtension::RevealSourceReturnUnblockedAttacker,
    )];
    let mut emitter = Emitter::default();
    let card = emitter.parameter(ValueType::Target);
    let controller = emitter.parameter(ValueType::Player);
    let returned = emitter.parameter(ValueType::Target);
    let defender = emitter.parameter(ValueType::Player);
    let battlefield = region(&mut emitter, RegionKind::Battlefield);
    emitter.require(Capability::CoreAction(ActionKind::PutTappedAttacking));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::PutTappedAttacking,
        inputs: vec![card, battlefield, controller, returned, defender],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(listed(
        keyword,
        activated(
            activation,
            NodeBody::from_program(emitter.finish(ProgramKind::Resolution)),
        ),
    ))
}

/// A region the program resolves.
fn region(emitter: &mut Emitter, kind: RegionKind) -> Register {
    let out = emitter.register(ValueType::Region);
    emitter.require(Capability::ZoneMoveProposal);
    emitter.require(Capability::RegionQuery);
    emitter.push(Operation::ResolveRegion {
        out,
        kind,
        owner: None,
    });
    out
}

/// The trigger at the beginning of the next end step.
fn end_step_trigger() -> crate::TriggerSpec {
    let mut spec = trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
    spec.step = Some(TriggerStep::End);
    spec
}

/// Unearth: return the card from the graveyard to the battlefield with
/// haste, as a sorcery; exile it at the next end step or if it would leave
/// the battlefield (rule 702.84a).
pub(super) fn unearth(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Graveyard]),
        ActivationTiming::Sorcery,
        "Unearth",
        PaidBy::Activation,
    )?;
    let mut emitter = Emitter::default();
    let card = emitter.target(ValueType::Target);
    let controller = emitter.parameter(ValueType::Player);
    let linked = emitter.parameter(ValueType::Ability);
    let battlefield = region(&mut emitter, RegionKind::Battlefield);
    emitter.require(Capability::CoreAction(ActionKind::Unearth));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::Unearth,
        inputs: vec![card, battlefield, controller, linked],
        continuation_slot: None,
        item_bound: 1,
    });
    let resolution = emitter.finish(ProgramKind::Resolution);
    let mut emitter = Emitter::default();
    let card = emitter.target(ValueType::Target);
    let controller = emitter.parameter(ValueType::Player);
    // The ability that arms the delayed exile takes the third register.
    emitter.register(ValueType::Ability);
    let exile = region(&mut emitter, RegionKind::Exile);
    emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![card, exile, controller],
    });
    let exiles = triggered(
        end_step_trigger(),
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    );
    Ok(parts(
        "Unearth",
        true,
        vec![
            part(
                activated(activation, NodeBody::from_program(resolution)),
                PartRole::Printed,
            ),
            part(exiles, PartRole::Scheduled),
        ],
    ))
}

/// Give each part the effects other readers take from its spec.
///
/// An ability's program is its behavior, but the catalog reads the
/// `EffectSpec` list too. Its consumers are the AST hash that the evidence
/// binds (`hash_program::ability_ast_hash`, `effect_structure`), the trigger
/// capture derivation (`catalog_builder_trigger_captures::for_spec`), the
/// static effect tables (`catalog_builder_static`) and the engine's unearth,
/// warp and keyword-cast resolution, which find the linked effect by its
/// spec. This is phase 3 debt that retires when those readers take the
/// program instead.
fn read_effects(keyword: &str, mut parts: Vec<NodePart>) -> Vec<NodePart> {
    let haste = || EffectSpec::GrantKeyword {
        keyword: crate::GrantedKeyword::Haste,
        recipient: crate::EffectRecipient::Source,
    };
    let schedule = |effect: crate::ScheduledPayload| EffectSpec::ScheduleEffect {
        boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
        unless_paid: None,
        effect,
    };
    let captured = |action: crate::ScheduledObjectAction| crate::ScheduledPayload::CapturedObject {
        subject: crate::EffectRecipient::Source,
        action,
    };
    let move_target = |destination: crate::ZoneMoveDestination| {
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
            destination,
            optional: false,
            granted: None,
            exile_on_departure: false,
        }))
    };
    let exile = || crate::ZoneMoveDestination::SharedRegion {
        region: RegionKind::Exile,
        placement: crate::ZoneMovePlacement::Top,
    };
    let source_to_battlefield = || {
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
        }))
    };
    let lists: Vec<Vec<EffectSpec>> = match keyword {
        "Unearth" => vec![
            vec![
                source_to_battlefield(),
                haste(),
                schedule(captured(crate::ScheduledObjectAction::Move(exile()))),
            ],
            vec![move_target(exile())],
        ],
        "Dash" => vec![
            vec![
                haste(),
                schedule(captured(crate::ScheduledObjectAction::Move(
                    crate::ZoneMoveDestination::OwnerHand,
                ))),
            ],
            vec![move_target(crate::ZoneMoveDestination::OwnerHand)],
        ],
        "Blitz" => vec![
            vec![
                haste(),
                schedule(captured(
                    crate::ScheduledObjectAction::SacrificeByObjectController,
                )),
            ],
            vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
            vec![EffectSpec::TriggerPlayerDraw {
                player: crate::TriggerPlayer::AbilityController,
                count: 1,
            }],
        ],
        "Warp" => vec![
            vec![schedule(crate::ScheduledPayload::Resolve(Box::new(
                EffectSpec::WarpExileSource,
            )))],
            vec![EffectSpec::WarpExileSource],
        ],
        "Ninjutsu" | "Commander ninjutsu" => vec![vec![source_to_battlefield()]],
        "Evoke" => vec![vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]],
        "Cascade" => vec![vec![EffectSpec::Cascade]],
        "Rebound" => vec![vec![EffectSpec::ReboundChoice]],
        "Madness" => vec![vec![EffectSpec::ResolveMadness]],
        "Megamorph" => vec![vec![EffectSpec::TurnSourceFaceUpWithPlusOneCounter]],
        "Disguise" => vec![
            vec![EffectSpec::turn_source_face_up()],
            vec![EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        ],
        "Plot" => vec![vec![EffectSpec::PlotSource]],
        "Miracle" => vec![vec![EffectSpec::MiracleCastInstruction]],
        _ => Vec::new(),
    };
    for (part, effects) in parts.iter_mut().zip(lists) {
        part.effects = effects;
    }
    if matches!(keyword, "Dash" | "Blitz")
        && let Some(part) = parts.first_mut()
    {
        part.duration = Some(crate::EffectDuration::WhileSource);
    }
    parts
}

/// The haste an alternative cost gives the permanent while the source
/// remains (rules 702.109a, 702.152a).
fn haste_continuous() -> Program {
    let mut emitter = Emitter::default();
    // The contribution reads the object the ability captured as it
    // resolved.
    emitter.capture(CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    let haste = emitter.constant(crate::GrantedKeyword::Haste.runtime_tag());
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::GrantKeyword,
        inputs: vec![haste],
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// The body of a cost that gives haste and schedules the ability at the
/// next end step: dash and blitz.
fn hasty_schedule() -> NodeBody {
    let mut emitter = Emitter::default();
    let source = emitter.parameter(ValueType::Object);
    let linked = emitter.parameter(ValueType::Ability);
    emitter.capture(CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    emitter.push(Operation::Capture {
        capture_tag: 0,
        value: source,
    });
    let duration = emitter.register(ValueType::Duration);
    emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::WhileSource,
    });
    emitter.require(Capability::CoreAction(ActionKind::CreateContinuousEffect));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateContinuousEffect,
        inputs: vec![linked, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    schedule_at_end(&mut emitter, linked);
    let mut body = NodeBody::from_program(emitter.finish(ProgramKind::Resolution));
    body.continuous = vec![haste_continuous()];
    body
}

/// Schedule the linked ability's program at the next end step.
fn schedule_at_end(emitter: &mut Emitter, linked: Register) {
    let boundary = emitter.register(ValueType::ScheduleBoundary);
    emitter.push(Operation::ConstScheduleBoundary {
        out: boundary,
        value: ScheduleBoundaryKind::any(ScheduleStep::End),
    });
    emitter.require(Capability::CoreAction(ActionKind::ScheduleProgram));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs: vec![linked, boundary],
        continuation_slot: None,
        item_bound: 1,
    });
}

/// Dash: the spell may be cast for its dash cost; the permanent has haste
/// and returns to its owner's hand at the next end step (rule 702.109a).
pub(super) fn dash(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Dash",
        PaidBy::ManaAndLife("declared cost component not paid by dash::cost"),
    )?;
    let mut emitter = Emitter::default();
    let card = emitter.target(ValueType::Target);
    let controller = emitter.parameter(ValueType::Player);
    let owner = emitter.register(ValueType::Player);
    emitter.require(Capability::OwnerQuery);
    emitter.push(Operation::Query {
        out: owner,
        kind: QueryKind::Owner,
        inputs: vec![card],
    });
    let hand = emitter.register(ValueType::Region);
    emitter.require(Capability::ZoneMoveProposal);
    emitter.require(Capability::RegionQuery);
    emitter.push(Operation::ResolveRegion {
        out: hand,
        kind: RegionKind::Hand,
        owner: Some(owner),
    });
    emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![card, hand, controller],
    });
    let returns = triggered(
        end_step_trigger(),
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    );
    Ok(parts(
        "Dash",
        false,
        vec![
            part(activated(activation, hasty_schedule()), PartRole::Printed),
            part(returns, PartRole::Scheduled),
        ],
    ))
}

/// Warp: the card may be cast from hand for its warp cost, and the permanent
/// is exiled at the next end step (rule 702.185a).
pub(super) fn warp(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Warp",
        PaidBy::ManaAndLife("declared cost component not paid by warp::cost"),
    )?;
    let mut emitter = Emitter::default();
    let linked = emitter.parameter(ValueType::Ability);
    schedule_at_end(&mut emitter, linked);
    let resolution = NodeBody::from_program(emitter.finish(ProgramKind::Resolution));
    let mut emitter = Emitter::default();
    let card = emitter.target(ValueType::Target);
    emitter.require(Capability::ZoneMoveProposal);
    emitter.require(Capability::CoreAction(ActionKind::WarpExileSource));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::WarpExileSource,
        inputs: vec![card],
        continuation_slot: None,
        item_bound: 1,
    });
    let exiles = triggered(
        end_step_trigger(),
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    );
    let mut node = parts(
        "Warp",
        false,
        vec![
            part(activated(activation, resolution), PartRole::Printed),
            part(exiles, PartRole::Scheduled),
        ],
    );
    if let NodeAbility::Group(group) = &mut node {
        group.declaration = Some(NodeDeclaration::AlternativeCast(AlternativeCast::Warp));
    }
    Ok(node)
}

/// Blitz: the spell may be cast for its blitz cost; the permanent has haste,
/// is sacrificed at the next end step, and draws a card for its controller
/// when it dies (rule 702.152a).
pub(super) fn blitz(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Blitz",
        PaidBy::Cast,
    )?;
    let mut emitter = Emitter::default();
    let card = emitter.target(ValueType::Target);
    emitter.require(Capability::CoreAction(ActionKind::SacrificeObject));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::SacrificeObject,
        inputs: vec![card],
        continuation_slot: None,
        item_bound: 1,
    });
    let sacrifices = triggered(
        end_step_trigger(),
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    );
    let mut dies = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    dies.from_zone = Some(AbilityZone::Battlefield);
    dies.to_zone = Some(AbilityZone::Graveyard);
    let mut emitter = Emitter::default();
    let controller = emitter.parameter(ValueType::Player);
    let one = emitter.constant(1);
    emitter.require(Capability::DrawProposal);
    emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs: vec![controller, one],
    });
    let draws = triggered(
        dies,
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    );
    let mut node = parts(
        "Blitz",
        false,
        vec![
            part(activated(activation, hasty_schedule()), PartRole::Printed),
            part(sacrifices, PartRole::Scheduled),
            part(draws, PartRole::Named("internal.blitz_death")),
        ],
    );
    if let NodeAbility::Group(group) = &mut node {
        group.declaration = Some(NodeDeclaration::AlternativeCast(AlternativeCast::Blitz));
    }
    Ok(node)
}

/// Miracle: the card may be cast for its miracle cost as it is drawn if it is
/// the first card drawn this turn (rule 702.94a).
pub(super) fn miracle(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let cost = declared_cost(lowering, ability, parameters)?;
    let spec = trigger::spec(TriggerEventKind::MiracleRevealed, TriggerSubject::Source);
    let program = deciding_action(
        ActionKind::MiracleChoice,
        1,
        [
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MiracleChoice),
        ],
    );
    Ok(declared(
        "Miracle",
        NodeDeclaration::Miracle(cost),
        vec![triggered(spec, vec![AbilityZone::Hand], program)],
    ))
}

/// Cloak and disguise supply the same opponent-only ward ability.
pub(super) fn face_down_ward() -> NodeAbility {
    let mut spec = trigger::spec(TriggerEventKind::BecomesTarget, TriggerSubject::Source);
    spec.controller_scope = TriggerControllerScope::OpponentOfSourceController;
    spec.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::Fixed(ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(2)],
        }),
        payer: crate::TriggerPlayer::SubjectController,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    let mut emitter = Emitter::default();
    let spell = emitter.parameter(ValueType::Object);
    let target = emitter.register(ValueType::Target);
    emitter.push(Operation::AsTarget {
        out: target,
        input: spell,
    });
    emitter.require(Capability::CoreAction(ActionKind::CounterStackObject));
    emitter.push(Operation::ApplyAction {
        kind: ActionKind::CounterStackObject,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    });
    triggered(
        spec,
        vec![AbilityZone::Battlefield],
        emitter.finish(ProgramKind::TriggerResolution),
    )
}

/// An Emerge cost includes exactly one creature sacrifice (rule 702.119).
/// The runtime reduces the declared generic mana using that payment.
pub(super) fn emerge(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let mut activation = mana_activation(
        lowering,
        ability,
        parameters,
        Some(vec![AbilityZone::Hand]),
        ActivationTiming::Any,
        "Emerge",
        PaidBy::Mana("declared cost component beside the emerge sacrifice"),
    )?;
    activation
        .additional_costs
        .push(crate::AdditionalCostSpec::Sacrifice(
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
        ));
    let body = NodeBody::from_program(Emitter::default().finish(ProgramKind::Resolution));
    Ok(cast("Emerge", vec![activated(activation, body)]))
}

pub(super) fn emerge_declaration(abilities: &[ir::Ability]) -> Option<usize> {
    let mut declarations = abilities
        .iter()
        .enumerate()
        .filter(|(_, ability)| {
            let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
                ability.as_ref()
            } else {
                *ability
            };
            matches!(
                ability,
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Emerge,
                    ..
                }
            )
        })
        .map(|(ordinal, _)| ordinal);
    let declaration = declarations.next()?;
    declarations.next().is_none().then_some(declaration)
}

#[cfg(test)]
#[path = "mechanic_face_down_tests.rs"]
mod mechanic_face_down_tests;

#[cfg(test)]
mod mutate_node_tests {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, ProgramKind, ProposalKind};

    #[test]
    fn mutate_declaration_refuses_unread_parameters() {
        let base = serde_json::json!({"kind":"Mechanic", "args":{
            "mechanic":"Mutate", "cost":{"parts":[{"Mana":[{"Generic":1},{"Color":"Blue"}]}]},
            "amount":null, "filter":null
        }});
        let lower = |value| {
            let ability: oracle_ir_grammar::model::ir::Ability =
                serde_json::from_value(value).unwrap();
            super::super::frame::lower_ability(
                &mut super::super::context::Lowering::default(),
                &ability,
            )
        };
        assert!(lower(base.clone()).is_ok());
        let mut missing = base.clone();
        missing["args"]["cost"] = serde_json::Value::Null;
        assert!(lower(missing).is_err());
        let mut amount = base.clone();
        amount["args"]["amount"] = serde_json::json!({"kind":"Constant","args":1});
        assert!(lower(amount).is_err());
        let mut filter = base;
        filter["args"]["filter"] = serde_json::json!({"kind":"Any"});
        assert!(lower(filter).is_err());
    }

    #[test]
    fn mutate_casting_and_combat_draw_compile_on_normal_path() {
        let source = serde_json::from_str(r#"{"oracle_id":"0b718d21-6873-4613-ad15-660d30527fcd","name":"Sea-Dasher Octopus","layout":"mutate","mana_cost":"{1}{U}{U}","type_line":"Creature — Octopus","power":"2","toughness":"2","oracle_text":"Mutate {1}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nFlash\nWhenever this creature deals combat damage to a player, draw a card.","keywords":["Mutate","Flash"]}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let mutate = card.card.faces[0].mutate.as_ref().unwrap();
        assert!(!mutate.from_graveyard);
        assert_eq!(
            mutate.mana_cost.symbols,
            [
                crate::ManaSymbol::Generic(1),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue)
            ]
        );
        let ability = card
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(catalog.faces[0].mutate.is_some());
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn mutate_combat_return_uses_target_owner_hand() {
        let source = serde_json::from_str(r#"{"oracle_id":"c5054364-2a19-4b70-869b-94d48b7b12c0","name":"Otrimi, the Ever-Playful","layout":"mutate","mana_cost":"{3}{B}{G}{U}","type_line":"Legendary Creature — Nightmare Beast","power":"6","toughness":"6","oracle_text":"Mutate {1}{B}{G}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nTrample\nWhenever this creature deals combat damage to a player, return target creature card with mutate from your graveyard to your hand.","keywords":["Mutate","Trample"]}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        assert!(
            matches!(ability.spec.targets.as_slice(), [target] if target.predicate == crate::TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate)
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: vizier_rules::QueryKind::Owner,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn mutate_cost_and_permission_keep_hybrid_and_zone() {
        let source = serde_json::from_str(r#"{"oracle_id":"e9137b54-3464-4f57-95e3-f94bf2ac854e","name":"Brokkos, Apex of Forever","layout":"mutate","mana_cost":"{2}{B}{G}{U}","type_line":"Legendary Creature — Elemental Nightmare Beast","power":"6","toughness":"6","oracle_text":"Mutate {2}{U/B}{G}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nTrample\nYou may cast this card from your graveyard using its mutate ability.","keywords":["Mutate","Trample"]}"#).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let mutate = card.card.faces[0].mutate.as_ref().unwrap();
        assert!(mutate.from_graveyard);
        assert_eq!(
            mutate.mana_cost.symbols,
            [
                crate::ManaSymbol::Generic(2),
                crate::ManaSymbol::Hybrid(crate::ManaKind::Blue, crate::ManaKind::Black),
                crate::ManaSymbol::Kind(crate::ManaKind::Green),
                crate::ManaSymbol::Kind(crate::ManaKind::Green)
            ]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        assert!(catalog.faces[0].mutate.unwrap().from_graveyard);
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod commander_ninjutsu_tests {
    use super::super::{NodeAbility, tests::audit};
    use crate::{AbilityZone, AdditionalCostExtension, AdditionalCostSpec, ManaKind, ManaSymbol};
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn commander_and_ordinary_ninjutsu_share_the_cost_and_action_but_not_zones() {
        let cases = [
            (
                "Commander ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand or the command zone tapped and attacking.)",
                "Commander ninjutsu",
                vec![AbilityZone::Hand, AbilityZone::Command],
            ),
            (
                "Ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand tapped and attacking.)",
                "Ninjutsu",
                vec![AbilityZone::Hand],
            ),
        ];
        let mut programs = Vec::new();
        for (text, keyword, zones) in cases {
            let audits = audit("Creature — Human Ninja", text);
            assert_eq!(audits.len(), 1, "{audits:?}");
            let Some(NodeAbility::Group(group)) = &audits[0].lowered else {
                panic!("{audits:?}");
            };
            assert_eq!(group.keyword, keyword);
            assert!(group.listed);
            assert_eq!(group.parts.len(), 1);
            let NodeAbility::Activated(ability) = &group.parts[0].ability else {
                panic!("{group:?}");
            };
            assert_eq!(ability.activation.zones, Some(zones));
            assert_eq!(
                ability.activation.mana_cost.as_ref().unwrap().symbols,
                [
                    ManaSymbol::Kind(ManaKind::Blue),
                    ManaSymbol::Kind(ManaKind::Black)
                ]
            );
            assert_eq!(
                ability.activation.additional_costs,
                [AdditionalCostSpec::Extension(
                    AdditionalCostExtension::RevealSourceReturnUnblockedAttacker
                )]
            );
            assert!(
                ability
                    .body
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::PutTappedAttacking,
                            ..
                        }
                    ))
            );
            assert!(!group.parts[0].effects.is_empty());
            programs.push(ability.body.program.clone());
        }
        assert_eq!(programs[0], programs[1]);
    }

    #[test]
    fn compiled_commander_ninjutsu_keeps_keyword_cost_and_activation_zones() {
        let mut source = super::super::tests::probe_source(
            "Creature — Human Ninja",
            "Commander ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand or the command zone tapped and attacking.)",
        );
        source.power = Some("1".into());
        source.toughness = Some("3".into());
        source.keywords = vec!["Commander ninjutsu".into()];
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert!(
            card.card
                .keywords
                .iter()
                .any(|keyword| keyword == "Commander ninjutsu")
        );
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "combat.ninjutsu")
            .expect("ninjutsu activation");
        assert_eq!(
            ability.spec.active_zones,
            [AbilityZone::Hand, AbilityZone::Command]
        );
        assert_eq!(
            ability.spec.additional_costs,
            [AdditionalCostSpec::Extension(
                AdditionalCostExtension::RevealSourceReturnUnblockedAttacker
            )]
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PutTappedAttacking,
                ..
            }
        )));
    }

    #[test]
    fn commander_and_ordinary_ninjutsu_render_only_their_exact_zones() {
        use crate::{ReminderPolicy, RulesTextRenderer};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (label, origin, zones) in [
            ("Ninjutsu", "your hand", vec![AbilityZone::Hand]),
            (
                "Commander ninjutsu",
                "your hand or the command zone",
                vec![AbilityZone::Hand, AbilityZone::Command],
            ),
        ] {
            let brief = format!("{label} {{U}}{{B}}");
            let full = format!(
                "{brief} ({{U}}{{B}}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from {origin} tapped and attacking.)"
            );
            let mut source = super::super::tests::probe_source("Creature — Human Ninja", &full);
            source.power = Some("1".into());
            source.toughness = Some("3".into());
            source.keywords = vec![label.to_owned()];
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
            let card = result.unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let mut catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let id = catalog.cards[0].id;
            let index = catalog
                .abilities
                .iter()
                .position(|ability| ability.activation.is_some())
                .unwrap();
            assert_eq!(catalog.abilities[index].active_zones.zones, zones);
            let printed = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(id);
            assert!(printed.is_complete(), "{:?}", printed.errors);
            assert_eq!(printed.plain_text(&catalog).unwrap(), brief);
            // An attributed display takes precedence over typed rendering.
            // Exercise the typed cost, action and zones without that override.
            catalog.abilities[index].display = None;
            for (policy, expected) in [
                (ReminderPolicy::None, &brief),
                (ReminderPolicy::Standard, &full),
            ] {
                let rendered = RulesTextRenderer::new(&catalog, policy).render_card(id);
                assert!(rendered.is_complete(), "{:?}", rendered.errors);
                assert_eq!(&rendered.plain_text(&catalog).unwrap(), expected);
            }
            for invalid in [
                vec![AbilityZone::Command],
                vec![AbilityZone::Command, AbilityZone::Hand],
                vec![AbilityZone::Hand, AbilityZone::Graveyard],
                vec![
                    AbilityZone::Hand,
                    AbilityZone::Command,
                    AbilityZone::Graveyard,
                ],
            ] {
                catalog.abilities[index].active_zones.zones = invalid;
                let rendered =
                    RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(id);
                assert!(!rendered.is_complete());
            }
            catalog.abilities[index].active_zones.zones = zones;
            catalog.abilities[index].additional_costs.clear();
            let rendered =
                RulesTextRenderer::new(&catalog, ReminderPolicy::Standard).render_card(id);
            assert!(!rendered.is_complete());
        }
    }
}
