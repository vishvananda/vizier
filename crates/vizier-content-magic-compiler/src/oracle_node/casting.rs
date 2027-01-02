//! Owner of the rules a card states about how it is cast: cost reductions,
//! additional and alternative costs, permissions and restrictions.
//!
//! Casting rules apply while a spell is cast (rule 601.2). Restrictions and
//! reductions lower to static programs; a Flashback permission declares the
//! face's alternative graveyard cost (rule 702.34a). Other forms refuse with
//! the capability they need.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::RestrictionKind;

use super::context::{Host, Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::group::{GroupKind, NodeGroup, NodePart, PartRole};
use super::mechanic::Parameters;
use super::mechanic_cast::{self, NodeDeclaration, restriction};
use super::static_ability::NodeStatic;
use super::{cost, cost_alternatives, cost_x};
use crate::EffectSpec;
use crate::self_spell_cost_reduction::Basis;

const TYPE: &str = "Ability";

pub(crate) fn defines_x(requirement: &ir::Condition) -> bool {
    let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        condition,
    } = requirement
    else {
        return false;
    };
    let ir::Condition::Compare {
        left: ir::Expr::AnnouncedX,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::CountObjects(objects),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::AnyOf(types),
    } = objects.as_ref()
    else {
        return false;
    };
    if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding.0)
        || !matches!(
            types.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Artifact),
                ir::ObjectFilter::CardType(CardType::Creature),
            ] | [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::CardType(CardType::Artifact),
            ]
        )
    {
        return false;
    }
    true
}

/// "X can't be greater than the number of players in the game."
fn limits_x_to_players(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::AnnouncedX,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::CountPlayers(ir::PlayerSet::All),
            },
        }
    )
}

/// "X can't be greater than the greatest toughness among creatures you
/// control."
fn limits_x_to_greatest_toughness(condition: &ir::Condition) -> bool {
    use ir::ObjectFilter as Filter;
    let ir::Condition::Compare {
        left: ir::Expr::AnnouncedX,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value:
                    ir::Expr::Aggregate {
                        objects,
                        property: ir::Property::Toughness,
                        aggregation: ir::Aggregation::Maximum,
                    },
            },
    } = condition
    else {
        return false;
    };
    let Some(Filter::AllOf(terms)) = objects.battlefield_filter() else {
        return false;
    };
    terms.len() == 2
        && terms
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Creature)))
        && terms.iter().any(|f| {
            matches!(
                f,
                Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        })
}

fn limits_x_to_snow_lands(condition: &ir::Condition) -> bool {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::SuperType;
    let ir::Condition::Compare {
        left: ir::Expr::AnnouncedX,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::CountObjects(objects),
            },
    } = condition
    else {
        return false;
    };
    let Some(Filter::AllOf(terms)) = objects.battlefield_filter() else {
        return false;
    };
    terms.len() == 3
        && terms
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Land)))
        && terms
            .iter()
            .any(|f| matches!(f, Filter::Supertype(SuperType::Snow)))
        && terms.iter().any(|f| {
            matches!(
                f,
                Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        })
}

/// "An untapped creature": the two parts in either order.
fn untapped_creature(parts: &[ir::ObjectFilter]) -> bool {
    let creature =
        |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::CardType(CardType::Creature));
    let untapped = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::Tapped))
    };
    matches!(parts, [first, second]
        if creature(first) && untapped(second) || untapped(first) && creature(second))
}

/// The gap for one printed part of a casting cost that no component takes.
fn untaken_part(part: &ir::CostPart) -> NodeCapability {
    NodeCapability::Engine(if matches!(part, ir::CostPart::DiscardHand) {
        "a discard of the whole hand beside a casting cost"
    } else if matches!(part, ir::CostPart::PlayerAction { .. }) {
        "a value that the caster chooses as a casting cost"
    } else if matches!(
        part,
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            ..
        }
    ) {
        "a blight X casting cost that the board bounds"
    } else {
        "part that a casting cost cannot take"
    })
}

/// Why a casting cost of a repeated form stays refused.
fn untaken_optional_cost(cost: &ir::Cost) -> &'static str {
    if cost
        .parts
        .iter()
        .any(|part| matches!(part, ir::CostPart::ManaAnyNumberOfTimes(..)))
    {
        "a mana cost paid any number of times"
    } else {
        "repeated additional casting cost"
    }
}

fn face_rule(declaration: NodeDeclaration) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "",
        listed: false,
        declaration: Some(declaration),
        parts: Vec::new(),
        catalog: None,
    }))
}

/// A zero count of permanents with the source's printed name is the
/// deployed self-name casting restriction. Other names cannot use this slot.
pub(super) fn no_source_named_permanent(
    condition: &ir::Condition,
    source_name: Option<&str>,
) -> bool {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(0),
            },
    } = condition
    else {
        return false;
    };
    matches!(objects.as_ref(), ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::Name(name),
    } if source_name == Some(name.as_str()))
}

/// A casting rule that applies while a condition holds.
fn conditional(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    rule: &ir::CastingRule,
) -> Lowered<NodeAbility> {
    match rule {
        ir::CastingRule::ReduceCost(reductions) => {
            conditional_reduction(lowering, ability, condition, reductions)
        }
        ir::CastingRule::AlternativeCost(payment) => {
            conditional_rule::lower(lowering, ability, Some(condition), payment)
        }
        ir::CastingRule::Flash {
            additional_cost: None,
        } => condition::flash(lowering, ability, condition),
        ir::CastingRule::AdditionalCost {
            cost,
            repetition: ir::CostRepetition::Once,
            optional: false,
        } if let ir::Condition::TargetsMatch {
            object: ir::ObjectRef::Source,
            kind,
            filter,
        } = condition
            && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
            && let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() =>
        {
            cost_condition::lower_increase(lowering, condition, kind, filter, *amount)
        }
        ir::CastingRule::Permission { .. }
        | ir::CastingRule::AdditionalCost { .. }
        | ir::CastingRule::AlternativeCostWithFlash(_)
        | ir::CastingRule::Require(_)
        | ir::CastingRule::Flash {
            additional_cost: Some(_),
        }
        | ir::CastingRule::ProhibitTargets { .. }
        | ir::CastingRule::RestrictMana { .. }
        | ir::CastingRule::SpendAsThoughAnyType
        | ir::CastingRule::If { .. }
        | ir::CastingRule::ReduceForEachPaid { .. }
        | ir::CastingRule::FlashWithRider(_)
        | ir::CastingRule::TaxPaidAsLife(_) => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("conditional casting rule of this form"),
        )),
    }
}

/// "This spell costs {1} less to cast for each" permanent of the quality that
/// you control.
pub(super) fn reduced_for_each_controlled(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    quality: &ir::ObjectFilter,
) -> Lowered<NodeAbility> {
    let controlled = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![
            quality.clone(),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]),
    };
    let each = ir::ManaReduction {
        color: None,
        amount: ir::Expr::CountObjects(Box::new(controlled)),
    };
    reduction::lower(lowering, ability, &[each])
}

/// A single election leaves the printed part intact, including its threshold.
/// The reduction applies once per payment, regardless of how many cards pay it.
fn optional_once(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    payment: &ir::Cost,
    reduces: u16,
) -> Lowered<NodeAbility> {
    if payment
        .parts
        .iter()
        .any(|part| matches!(part, ir::CostPart::ManaAnyNumberOfTimes(..)))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine(untaken_optional_cost(payment)),
        ));
    }
    let costs = match cost::revealed_creature_type(payment) {
        Some(subtype) => vec![cost::behold(subtype, None, false, true)],
        None => printed_components(lowering, ability, payment)?,
    };
    let [each] = costs.as_slice() else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("an optional cost of several parts that are paid together"),
        ));
    };
    if matches!(
        each,
        crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Counted { .. })
    ) || lowering.mana_x
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("two numbers of one cost that one X cannot state"),
        ));
    }
    Ok(face_rule(NodeDeclaration::AdditionalCosts(vec![
        crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Counted {
            each: Box::new(each.clone()),
            amount: vizier_content_magic::CostAmount::Optional,
            reduces,
        }),
    ])))
}

/// One casting rule of a card.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    rule: &ir::CastingRule,
) -> Lowered<NodeAbility> {
    match rule {
        // Rule 601.2f: a reduction lowers the generic part of the total
        // cost, and one that depends on a condition applies when it holds.
        ir::CastingRule::If {
            condition,
            rule: inner,
        } => conditional(lowering, ability, condition, inner),
        ir::CastingRule::Permission { .. } => flashback(lowering, ability, rule),
        // The mandatory payment is part of the spell's total cost (rule
        // 601.2f), and chosen discards must be distinct cards in hand.
        // The two-card bound keeps repeated recipient disclosure checks small;
        // larger payments need a shared per-projection payment witness.
        ir::CastingRule::AdditionalCost {
            cost: payment,
            optional: false,
            repetition: ir::CostRepetition::Once,
        } => {
            let costs = printed_components(lowering, ability, payment)?;
            Ok(face_rule(NodeDeclaration::AdditionalCosts(costs)))
        }
        ir::CastingRule::AdditionalCost {
            cost: payment,
            optional: false,
            repetition: ir::CostRepetition::TargetsBeyond(free),
        } => {
            let free_targets = u16::try_from(*free)
                .ok()
                .filter(|n| *n == 1)
                .ok_or_else(|| {
                    lowering.refuse(
                        TYPE,
                        ability,
                        NodeCapability::Engine("additional cost for each target from the first"),
                    )
                })?;
            let [ir::CostPart::Mana(symbols)] = payment.parts.as_slice() else {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("per target mana"),
                ));
            };
            let mana = mechanic_cast::declared_mana(lowering, payment, symbols)?;
            if mana.symbols.is_empty()
                || mana
                    .symbols
                    .iter()
                    .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
            {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("per target mana"),
                ));
            }
            Ok(face_rule(NodeDeclaration::TargetCountCost(
                crate::TargetCountCostIncreaseSpec {
                    free_targets,
                    cost: mana,
                },
            )))
        }
        ir::CastingRule::AdditionalCost {
            cost: payment,
            optional: true,
            repetition: ir::CostRepetition::Once,
        } if super::counted_cost::is_any_number(payment) => {
            Ok(face_rule(NodeDeclaration::AdditionalCosts(
                super::counted_cost::any_number(lowering, payment, 0)?,
            )))
        }
        // "You may" (rule 601.2b): the caster takes the part once or not.
        ir::CastingRule::AdditionalCost {
            cost: payment,
            optional: true,
            repetition: ir::CostRepetition::Once,
        } => optional_once(lowering, ability, payment, 0),
        ir::CastingRule::AdditionalCost { cost, .. } => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine(untaken_optional_cost(cost)),
        )),
        ir::CastingRule::AlternativeCost(payment) => {
            conditional_rule::lower(lowering, ability, None, payment)
        }
        ir::CastingRule::AlternativeCostWithFlash(_) => {
            Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("alternative cost")))
        }
        ir::CastingRule::ReduceCost(reductions) => reduction::lower(lowering, ability, reductions),
        ir::CastingRule::ReduceForEachPaid {
            reductions,
            cost: payment,
        } => {
            let Some(reduces) = super::counted_cost::generic_reduction(reductions) else {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("reduction for each optional payment of colored mana"),
                ));
            };
            if super::counted_cost::fixed_evidence(payment) {
                return optional_once(lowering, ability, payment, reduces);
            }
            let costs = super::counted_cost::any_number(lowering, payment, reduces)?;
            if super::counted_cost::conflicts(&costs, lowering.mana_x) {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("two numbers of one cost that one X cannot state"),
                ));
            }
            Ok(face_rule(NodeDeclaration::AdditionalCosts(costs)))
        }
        ir::CastingRule::Require(condition) if limits_x_to_snow_lands(condition) => Ok(face_rule(
            NodeDeclaration::Maximum(crate::VariableMaximum::ControlledSnowLands),
        )),
        ir::CastingRule::Require(condition) if limits_x_to_greatest_toughness(condition) => {
            Ok(face_rule(NodeDeclaration::Maximum(
                crate::VariableMaximum::GreatestControlledToughness,
            )))
        }
        ir::CastingRule::Require(condition) if limits_x_to_players(condition) => Ok(face_rule(
            NodeDeclaration::Maximum(crate::VariableMaximum::PlayersInGame),
        )),
        ir::CastingRule::Require(condition) if defines_x(condition) => {
            Ok(face_rule(NodeDeclaration::Definition(
                crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards,
            )))
        }
        ir::CastingRule::Require(condition)
            if no_source_named_permanent(
                condition,
                lowering
                    .printed_face
                    .as_ref()
                    .map(|face| face.name.as_str()),
            ) =>
        {
            Ok(face_rule(NodeDeclaration::Restriction(
                crate::CardCastingRestriction::NoPermanentNamedOnBattlefield,
            )))
        }
        ir::CastingRule::Require(required) => condition::lower(lowering, ability, required),
        ir::CastingRule::ProhibitTargets {
            domain:
                ir::ObjectDomain {
                    kind: ir::ObjectKind::Permanent,
                    zones,
                },
            filter: ir::ObjectFilter::Not(excluded),
        } if zones.as_slice() == [ir::EventZone::Battlefield]
            && matches!(excluded.as_ref(), ir::ObjectFilter::Tapped) =>
        {
            Ok(face_rule(NodeDeclaration::Restriction(
                crate::CardCastingRestriction::NoUntappedPermanentTargets,
            )))
        }
        // Every target of this Aura is a creature (rule 303.4a), and its
        // text names the creature.
        ir::CastingRule::ProhibitTargets {
            domain:
                ir::ObjectDomain {
                    kind: ir::ObjectKind::Permanent,
                    zones,
                },
            filter: ir::ObjectFilter::AllOf(parts),
        } if lowering.host == Some(Host::Typed(crate::PermanentType::Creature))
            && zones.as_slice() == [ir::EventZone::Battlefield]
            && untapped_creature(parts) =>
        {
            Ok(face_rule(NodeDeclaration::Restriction(
                crate::CardCastingRestriction::NoUntappedCreatureTargets,
            )))
        }
        ir::CastingRule::ProhibitTargets { .. } => {
            let gap = "target prohibition but of untapped permanents";
            Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)))
        }
        ir::CastingRule::FlashWithRider(rider) => {
            let cleanup = lowering.field("FlashWithRider", |lowering| {
                super::delayed::flash_cleanup(lowering, rider)
            })?;
            let permission = NodeAbility::Static(NodeStatic {
                contribution: None,
                grant: None,
                effects: Vec::new(),
                program: restriction(RestrictionKind::FlashWithCleanupSacrifice, &[]),
                zones: Some(vec![
                    crate::AbilityZone::Hand,
                    crate::AbilityZone::Library,
                    crate::AbilityZone::Graveyard,
                    crate::AbilityZone::Exile,
                    crate::AbilityZone::Stack,
                ]),
                additional_costs: Vec::new(),
                event_body: None,
            });
            Ok(NodeAbility::Group(Box::new(NodeGroup {
                kind: GroupKind::Cast,
                keyword: "",
                listed: false,
                declaration: None,
                parts: vec![
                    super::group::part(permission, PartRole::Printed),
                    super::group::part(cleanup, PartRole::Scheduled),
                ],
                catalog: Some((
                    "static.flash_cleanup_sacrifice",
                    "casting.flash_cleanup_sacrifice",
                )),
            })))
        }
        ir::CastingRule::Flash {
            additional_cost: Some(payment),
        } => {
            if matches!(payment.parts.as_slice(), [ir::CostPart::Behold { .. }]) {
                let cost = lowering.field("additional_cost", |lowering| {
                    cost::behold_payment(lowering, payment, true)
                })?;
                return Ok(face_rule(NodeDeclaration::AdditionalCosts(vec![cost])));
            }
            if !matches!(payment.parts.as_slice(), [ir::CostPart::Mana(_)]) {
                // `AdditionalCostDefinition::Flash` holds one mana cost.
                return Err(lowering.refuse(
                    "Cost",
                    payment,
                    NodeCapability::Engine("a flash cost beyond mana or a behold"),
                ));
            }
            let mana = lowering.field("additional_cost", |lowering| {
                mechanic_cast::declared_cost(
                    lowering,
                    ability,
                    Parameters {
                        cost: Some(payment),
                        amount: None,
                        filter: None,
                    },
                )
            })?;
            if mana.symbols.contains(&crate::ManaSymbol::Variable) {
                return Err(lowering.refuse(
                    "Cost",
                    payment,
                    NodeCapability::Slot("fixed flash cost"),
                ));
            }
            Ok(face_rule(NodeDeclaration::AdditionalCosts(vec![
                crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Flash(mana)),
            ])))
        }
        ir::CastingRule::Flash {
            additional_cost: None,
        } => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("flash without a cost or a condition"),
        )),
        ir::CastingRule::RestrictMana { .. } if lowering.spell_x => {
            super::damage_payment::allowed(rule)
                .map(|kinds| face_rule(NodeDeclaration::ManaForX(kinds)))
                .ok_or_else(|| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("mana spent on X"))
                })
        }
        ir::CastingRule::RestrictMana {
            portion: ir::ManaCostPortion::All,
            filter,
        } => spell_payment::lower(lowering, ability, filter),
        ir::CastingRule::RestrictMana {
            portion: ir::ManaCostPortion::X,
            ..
        }
        | ir::CastingRule::SpendAsThoughAnyType
        | ir::CastingRule::TaxPaidAsLife(_) => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("restriction on the mana that pays a spell"),
        )),
    }
}

#[path = "casting/components.rs"]
pub(super) mod components;
#[path = "casting/condition.rs"]
mod condition;
pub(crate) use condition::MECHANIC as CAST_CONDITION_MECHANIC;
pub(super) use condition::caster_program;
#[path = "casting/conditional_rule.rs"]
mod conditional_rule;

#[path = "casting/spell_payment.rs"]
mod spell_payment;

#[path = "casting/cost_condition.rs"]
mod cost_condition;

#[path = "casting/reduction.rs"]
mod reduction;
pub(super) use reduction::scaled;

/// "This spell has flash as long as <condition>": the same permission as the
/// casting rule (rule 702.8a).
pub(super) fn flash_if(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
) -> Lowered<NodeAbility> {
    condition::flash(lowering, ability, condition)
}

/// Flashback lets an owner cast this instant or sorcery from their graveyard
/// for its alternative cost and exiles it on leaving the stack (rule 702.34a).
fn flashback(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    rule: &ir::CastingRule,
) -> Lowered<NodeAbility> {
    use ir::ObjectFilter::CardType as Type;
    let ir::CastingRule::Permission {
        origin: ir::CastingOrigin::Flashback,
        player: ir::PlayerRef::OwnerOf(source),
        from:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::OwnerOf(owned)),
                zone: ir::EventZone::Graveyard,
            },
        require: ir::ObjectFilter::AnyOf(types),
        cost,
        leave_stack: Some(ir::Destination::Exile),
    } = rule
    else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("a casting permission of this form"),
        ));
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source)
        || !matches!(owned.as_ref(), ir::ObjectRef::Source)
        || !matches!(
            types.as_slice(),
            [Type(CardType::Instant), Type(CardType::Sorcery)]
                | [Type(CardType::Sorcery), Type(CardType::Instant)]
        )
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("a casting permission of this form"),
        ));
    }
    let (mana, additional) = flashback_cost(lowering, cost)?;
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Flashback",
        listed: false,
        declaration: Some(NodeDeclaration::Flashback(mana, additional)),
        parts: Vec::new(),
        catalog: None,
    })))
}

/// "Flashback {cost}. This spell costs {X} less to cast this way, where X is
/// ...": the flashback declaration and a counted reduction of the spell's own
/// cost that only that cast takes (rules 601.2f and 702.34a).
pub(super) fn reduced_flashback(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    value: &ir::Expr,
) -> Lowered<NodeAbility> {
    let (mana, additional) = flashback_cost(lowering, cost)?;
    let (program, register) = lowering.field("modifier", |lowering| {
        super::activation_cost::counted(lowering, value, "cost reduction basis")
    })?;
    if mana.symbols.contains(&crate::ManaSymbol::Variable) {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("alternative cost")));
    }
    let mut part = NodePart::new(
        reduction::by_count(
            RestrictionKind::SelfSpellCostReductionByCountOfFlashback,
            [1, i64::from(register)],
            None,
        ),
        "static.counted_cost",
        "cost.reduction.self_per_count",
    );
    part.condition = Some(program);
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "Flashback",
        listed: false,
        declaration: Some(NodeDeclaration::Flashback(mana, additional)),
        parts: vec![part],
        catalog: None,
    })))
}

/// The mana parts make the flashback mana cost, and every other part joins
/// the same payment (rules 118.9 and 702.34a). The other parts lower one by
/// one, with the readers that spell costs use.
fn flashback_cost(
    lowering: &mut Lowering,
    cost: &ir::Cost,
) -> Lowered<(crate::ManaCostExpr, Vec<crate::AdditionalCostSpec>)> {
    let mut symbols = Vec::new();
    let mut additional = Vec::new();
    for part in &cost.parts {
        if let ir::CostPart::Mana(mana) = part {
            if !mana.iter().all(|symbol| {
                matches!(
                    symbol,
                    ir::ManaSymbol::Generic(_)
                        | ir::ManaSymbol::Color(_)
                        | ir::ManaSymbol::Hybrid(..)
                        | ir::ManaSymbol::X
                )
            }) {
                return Err(lowering.refuse(
                    "Cost",
                    cost,
                    NodeCapability::Slot("flashback mana cost"),
                ));
            }
            symbols.extend_from_slice(mana);
        } else if let ir::CostPart::Behold { .. } = part {
            return Err(lowering.refuse(
                "Cost",
                cost,
                NodeCapability::Engine("a behold cost of more than one object"),
            ));
        } else if reads_unannounced_value(part) {
            return Err(lowering.refuse(
                "Cost",
                cost,
                NodeCapability::Engine("an X object count in a flashback cost"),
            ));
        } else if let ir::CostPart::Discard {
            count: ir::Expr::AnnouncedX,
            ..
        } = part
            && let Some(discard) = cost_x::payment(part)
        {
            // The announced X counts the cards, as for an additional cost.
            additional.push(discard);
        } else {
            additional.extend(components::lower(lowering, part)?.ok_or_else(|| {
                lowering.refuse("Cost", cost, crate::oracle_node::cost_gaps::printed(part))
            })?);
        }
    }
    if additional.len() > 1 && !components::payable_at_resolution(&additional) {
        return Err(lowering.refuse("Cost", cost, components::UNPAYABLE_LIST));
    }
    // One number cannot be both an {X} of the mana and a count of objects
    // (rule 107.3i holds, but no payment states both here).
    let mana_x = symbols
        .iter()
        .any(|symbol| matches!(symbol, ir::ManaSymbol::X));
    if mana_x && additional.iter().any(counts_x) {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("an X object count in a flashback cost"),
        ));
    }
    let mana = if !symbols.is_empty() {
        mechanic_cast::declared_mana(lowering, cost, &symbols)?
    } else if !additional.is_empty() {
        // A cost with no mana symbol has a mana cost of zero.
        crate::ManaCostExpr {
            symbols: Vec::new(),
        }
    } else {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("flashback mana cost")));
    };
    Ok((mana, additional))
}

/// Whether the announced X fixes how often the part is paid.
fn counts_x(part: &crate::AdditionalCostSpec) -> bool {
    matches!(
        part,
        crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::Counted {
                amount: vizier_content_magic::CostAmount::ChosenX,
                ..
            } | crate::AdditionalCostExtension::DiscardXCards(_)
        )
    )
}

/// Whether the part takes a number of objects that a value fixes, which is
/// not the announced X of a counted part.
fn reads_unannounced_value(part: &ir::CostPart) -> bool {
    let announced = |count: &ir::Count| matches!(count, ir::Count::Exactly(amount) if !matches!(amount, ir::Expr::Constant(_) | ir::Expr::AnnouncedX));
    if let ir::CostPart::Discard { count, .. } = part {
        !matches!(count, ir::Expr::Constant(_) | ir::Expr::AnnouncedX)
    } else if let ir::CostPart::Sacrifice { choose, .. } = part {
        choose.as_ref().is_some_and(announced)
    } else if let ir::CostPart::Move { selections, .. } = part {
        selections
            .iter()
            .any(|selection| selection.choose.as_ref().is_some_and(announced))
    } else {
        false
    }
}

/// The restriction of a spell's own reduction, then its colored units, which
/// the decoder of the reduction reads (rule 118.7b).
fn self_reduction(
    kind: RestrictionKind,
    values: &[i64],
    colored: Option<vizier_content_magic::ColoredCostReduction>,
) -> vizier_rules::Program {
    let mut emitter = super::emit::Emitter::default();
    if let Some(capability) = kind.required_capability() {
        emitter.require(capability);
    }
    let inputs = values
        .iter()
        .map(|value| emitter.constant(*value))
        .collect();
    emitter.push(vizier_rules::Operation::EmitRestriction { kind, inputs });
    if let Some(colored) = colored {
        let inputs = colored
            .units
            .into_iter()
            .chain([u8::from(colored.spills_into_generic)])
            .map(|value| emitter.constant(i64::from(value)))
            .collect();
        emitter.push(vizier_rules::Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostAdjustmentColored,
            inputs,
        });
    }
    emitter.finish(vizier_rules::ProgramKind::ContinuousContribution)
}

/// "This spell costs {N} less to cast if <condition>": a static ability of
/// the spell that reduces the generic part of its total cost (rule 601.2f).
fn conditional_reduction(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    reductions: &[ir::ManaReduction],
) -> Lowered<NodeAbility> {
    // A colored unit that the cost cannot take reduces generic mana
    // (rule 118.7c).
    let Some(super::rule_change::Units {
        generic: amount,
        colored,
        ..
    }) = super::rule_change::reduction_units(lowering, reductions, true)?
    else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("cost reduction of this amount or color"),
        ));
    };
    if colored.is_some() {
        return cost_condition::lower(lowering, ability, condition, amount, colored);
    }
    if let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
        && let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            kind: ir::ObjectKind::Permanent,
            filter,
        } = objects.as_ref()
        && let Some(program) = super::rule_change::controlled_subtype_discount(filter, amount)
    {
        return Ok(rule(
            "static.controlled_subtype_cost",
            "cost.reduction.self_if_controls_subtype",
            NodeAbility::Static(NodeStatic {
                contribution: None,
                grant: None,
                effects: Vec::new(),
                program,
                zones: None,
                additional_costs: Vec::new(),
                event_body: None,
            }),
        ));
    }
    if let ir::Condition::ExistsPlayer {
        players,
        binding,
        condition,
    } = condition
        && let Some(crate::EffectCondition::OpponentCountersAtLeast(threshold)) =
            super::scoped::player_operand(players, binding, condition)
    {
        return Ok(rule(
            "static.corrupted_cost",
            "cost.reduction.self_if_opponent_counters",
            NodeAbility::Static(NodeStatic {
                contribution: None,
                grant: None,
                effects: Vec::new(),
                program: restriction(
                    RestrictionKind::SelfSpellCostReductionIfOpponentCounters,
                    &[
                        i64::from(amount),
                        threshold.counter.runtime_tag(),
                        i64::from(threshold.count),
                    ],
                ),
                zones: None,
                additional_costs: Vec::new(),
                event_body: None,
            }),
        ));
    }
    let (basis, kind, syntax, mechanic) = if targets_tapped_creature(condition) {
        (
            Basis::TargetsTappedCreature,
            RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature,
            "static.self_spell_cost_reduction_tapped_target",
            "cost.reduction.self_if_targets_tapped_creature",
        )
    } else if controller_attacked(condition) {
        (
            Basis::ControllerAttacked,
            RestrictionKind::SelfSpellCostReductionIfControllerAttacked,
            "static.raid_cost_reduction",
            "cost.reduction.self_if_controller_attacked",
        )
    } else if bargained(condition) {
        (
            Basis::Bargained,
            RestrictionKind::SelfSpellCostReductionIfBargained,
            "static.bargain_cost_reduction",
            "cost.reduction.self_if_bargained",
        )
    } else {
        return cost_condition::lower(lowering, ability, condition, amount, None);
    };
    let effect = match basis {
        Basis::ControllerAttacked | Basis::Bargained => {
            EffectSpec::SelfSpellCostReductionIfBargained { amount, basis }
        }
        Basis::TargetsTappedCreature => EffectSpec::SpellCostReduction { amount, basis },
        Basis::TargetsSource => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("cost reduction condition"),
            ));
        }
    };
    Ok(rule(
        syntax,
        mechanic,
        NodeAbility::Static(NodeStatic {
            contribution: None,
            grant: None,
            effects: vec![effect],
            program: restriction(kind, &[i64::from(amount)]),
            zones: None,
            additional_costs: Vec::new(),
            event_body: None,
        }),
    ))
}

/// A casting rule the catalog names by its own syntax form and mechanic.
fn rule(syntax: &'static str, mechanic: &'static str, ability: NodeAbility) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Cast,
        keyword: "",
        listed: false,
        declaration: None,
        parts: vec![NodePart {
            ability,
            role: PartRole::Printed,
            syntax_form: None,
            mechanic_id: None,
            preparation: None,
            condition: None,
            effects: Vec::new(),
            duration: None,
            depth: 0,
        }],
        catalog: Some((syntax, mechanic)),
    }))
}

/// The spell targets a tapped creature (rule 601.2c).
fn targets_tapped_creature(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::TargetsMatch {
            object: ir::ObjectRef::Source,
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(filters),
        } if matches!(
            filters.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Creature), ir::ObjectFilter::Tapped]
                | [ir::ObjectFilter::Tapped, ir::ObjectFilter::CardType(CardType::Creature)]
        )
    )
}

/// The controller attacked this turn (raid, rule 207.2c).
fn controller_attacked(condition: &ir::Condition) -> bool {
    matches!(condition,
        ir::Condition::Compare {
            left: ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        } if matches!(event.as_ref(), ir::EventSpec::Player {
            event: ir::PlayerEvent::Attacks,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        })
    )
}

/// The spell was cast with its bargain cost paid (rule 702.166).
fn bargained(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Bargained),
        }
    )
}

impl NodeDeclaration {
    /// A permanent has no following spell instructions to carry the extra
    /// cost. Its permission is announced with its own spell (601.2b, 601.2f).
    pub(crate) fn permanent_spell(&self) -> Option<NodeAbility> {
        use crate::{AdditionalCostExtension as Cost, AdditionalCostSpec};
        let Self::AdditionalCosts(costs) = self else {
            return None;
        };
        let mechanic = if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(Cost::Flash(_))]
        ) {
            "casting.paid_flash"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(Cost::Behold { .. })]
        ) {
            "casting.behold"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(Cost::Waterbend(_))]
        ) {
            "casting.waterbend"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(
                Cost::ReturnPermanentsToHand { .. }
            )]
        ) {
            "casting.return_permanent"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(
                Cost::ExileCardsFromYourGraveyard { .. }
            )]
        ) {
            "casting.exile_graveyard_cards"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Sacrifice(_)
                | AdditionalCostSpec::Extension(Cost::SacrificePermanents { .. })]
        ) {
            "casting.sacrifice_permanent"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Exhaust(_)
                | AdditionalCostSpec::Extension(Cost::TapPermanentCount { .. })]
        ) {
            "casting.tap_permanents"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(Cost::Counted {
                amount: vizier_content_magic::CostAmount::Optional,
                ..
            })]
        ) {
            // The cast record keeps whether the part was taken (rule 601.2b),
            // which "if its additional cost was paid" reads.
            "casting.additional_cost"
        } else if matches!(
            costs.as_slice(),
            [AdditionalCostSpec::Extension(Cost::Counted { reduces, .. })] if *reduces > 0
        ) {
            // "Sacrifice any number of creatures. This spell costs {2} less
            // for each": the payment only lowers the price (rule 601.2f).
            "casting.additional_cost"
        } else if !costs.is_empty() && costs.iter().all(paid_as_announced) {
            "casting.additional_cost"
        } else {
            return None;
        };
        let mut spell = super::frame::NodeBody::from_program(
            super::emit::Emitter::default().finish(vizier_rules::ProgramKind::Resolution),
        );
        spell.additional_costs.clone_from(costs);
        Some(rule(mechanic, mechanic, NodeAbility::Spell(spell)))
    }
}

/// A mandatory cost that reads no X and leaves nothing for the permanent to
/// read. The payment owner of every spell pays it (rule 601.2h).
fn paid_as_announced(cost: &crate::AdditionalCostSpec) -> bool {
    use crate::{AdditionalCostExtension as Cost, AdditionalCostSpec};
    matches!(
        cost,
        AdditionalCostSpec::Sacrifice(_)
            | AdditionalCostSpec::Exile(_)
            | AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(_))
            | AdditionalCostSpec::Extension(
                Cost::DiscardChosenCard
                    | Cost::DiscardPermanentsOfType { .. }
                    | Cost::DiscardMatching { .. }
                    | Cost::DiscardCard { .. }
                    | Cost::ExileCardFromHand { .. }
                    | Cost::Alternatives { .. }
                    | Cost::SacrificePermanentOrPay { .. }
                    | Cost::SacrificePermanentOrPayMana { .. }
            )
    )
}

/// The components that the printed parts of an additional cost state.
fn printed_components(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    payment: &ir::Cost,
) -> Lowered<Vec<crate::AdditionalCostSpec>> {
    Ok(match payment.parts.as_slice() {
        [part] if let Some(cost) = cost_x::payment(part) => vec![cost],
        [
            ir::CostPart::Keyword {
                action: ir::CostKeyword::CollectEvidence,
                amount: Some(amount),
            },
        ] => {
            let requirement = if let ir::Expr::Constant(value) = amount {
                u16::try_from(*value)
                    .ok()
                    .map(vizier_content_magic::EvidenceRequirement::Fixed)
            } else if matches!(
                amount,
                ir::Expr::Earlier {
                    what: ir::EarlierObjects::Targeted,
                    measure: ir::ObjectMeasure::Total(ir::Property::ManaValue),
                    result: None,
                    filter: None,
                    by: None
                }
            ) {
                Some(vizier_content_magic::EvidenceRequirement::TargetManaValue)
            } else {
                None
            }
            .ok_or_else(|| {
                lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("collect evidence amount"),
                )
            })?;
            vec![crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::CollectEvidence(requirement),
            )]
        }
        [ir::CostPart::Behold { .. }] => {
            vec![cost::behold_payment(lowering, payment, false)?]
        }
        [ir::CostPart::Choice(options)]
            if options.first().is_some_and(|option| {
                matches!(option.parts.as_slice(), [ir::CostPart::Behold { .. }])
                    || cost::revealed_creature_type(option).is_some()
            }) =>
        {
            vec![cost::behold_payment(lowering, payment, false)?]
        }
        [part @ ir::CostPart::Waterbend(symbols)] => {
            // `AdditionalCostDefinition::Waterbend` holds a fixed
            // amount.
            let cost = cost::waterbend_cast(symbols).ok_or_else(|| {
                let gap = if symbols
                    .iter()
                    .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
                {
                    NodeCapability::Engine("a waterbend amount that X fixes")
                } else {
                    NodeCapability::Slot("generic waterbend cost")
                };
                lowering.refuse("CostPart", part, gap)
            })?;
            vec![cost]
        }
        [part @ ir::CostPart::Energy(..)] => vec![cost::lower_energy(lowering, part)?],
        [ir::CostPart::BeholdAndExile(what)] if let Some(behold) = cost::behold_and_exile(what) => {
            vec![behold]
        }
        [
            ir::CostPart::Reveal {
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
                filter,
                random: false,
            },
        ] if let Some(card) = cost::revealed_card(filter) => {
            vec![crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RevealCardsFromHand { card, count: 1 },
            )]
        }
        [part @ ir::CostPart::Choice(options)] => {
            vec![cost_alternatives::lower(
                lowering,
                part,
                options,
                cost_alternatives::ManaAlternative::Admitted,
            )?]
        }
        // Every other part is a component that additional and
        // alternative costs share.
        parts => {
            let mut costs = Vec::new();
            for part in parts {
                let Some(mut lowered) = components::lower(lowering, part)? else {
                    return Err(lowering.refuse(TYPE, ability, untaken_part(part)));
                };
                costs.append(&mut lowered);
            }
            if costs.is_empty() {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("casting cost parts that cannot be combined"),
                ));
            }
            if !components::combinable(&costs) {
                return Err(lowering.refuse(TYPE, ability, components::UNPAYABLE_LIST));
            }
            if super::counted_cost::conflicts(&costs, lowering.mana_x) {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("two numbers of one cost that one X cannot state"),
                ));
            }
            costs
        }
    })
}
