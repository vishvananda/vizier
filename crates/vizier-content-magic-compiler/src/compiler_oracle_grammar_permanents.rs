//! Static battlefield selectors and source entry replacement operands.

use oracle_ir::counter::{CounterKind as OracleCounter, CounterName};
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{ArtifactType, CardType, SuperType},
};

use crate::{
    CounterKind, EffectSpec, NumberExpr, PermanentType, StaticControllerScope,
    StaticObjectRelation, StaticPermanentEffect, StaticPermanentSelector,
};

use super::super::keywords::granted_flag;
use super::{Lowered, activation, aura, color, single_operation, target_move, tokens};

pub(super) fn controller_rules(changes: &[ir::Change]) -> Option<Lowered> {
    let [ir::Change::PlayerRule(ir::PlayerRule::HandSize(rule))] = changes else {
        return None;
    };
    let maximum = match rule {
        ir::HandSizeRule::Unlimited => crate::MaximumHandSize::Unlimited,
        ir::HandSizeRule::Set(ir::Expr::Constant(amount)) => {
            crate::MaximumHandSize::Fixed(u16::try_from(*amount).ok()?)
        }
        ir::HandSizeRule::Set(_) | ir::HandSizeRule::Adjust(_) => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticMaximumHandSize {
            player: crate::StaticPlayerReference::SourceController,
            maximum,
        }),
        "restriction.maximum_hand_size",
        "cleanup.maximum_hand_size",
    ))
}

pub(super) fn attached_transformation(host: aura::Host, changes: &[ir::Change]) -> Option<Lowered> {
    if matches!(host, aura::Host::Player) {
        return None;
    }
    let [
        types @ ..,
        ir::Change::RemoveAllAbilities,
        ir::Change::GrantAbility(grant),
    ] = changes
    else {
        return None;
    };
    let (colorless, types) = match types {
        [
            ir::Change::Colors {
                mode: ir::ChangeMode::Set,
                colors,
            },
            remaining @ ..,
        ] if colors.is_empty() => (true, remaining),
        _ => (false, types),
    };
    let (card_type, subtype) = match types {
        [ir::Change::SetCardTypes(types)] if matches!(types.as_slice(), [CardType::Land]) => {
            (PermanentType::Land, None)
        }
        [
            ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Artifact(
                subtypes,
            ))),
            ir::Change::SetCardTypes(types),
        ] if matches!(types.as_slice(), [CardType::Artifact]) => {
            let subtype = match subtypes.as_slice() {
                [ArtifactType::Clue] => "Clue",
                [ArtifactType::Treasure] => "Treasure",
                _ => return None,
            };
            (PermanentType::Artifact, Some(subtype.to_owned()))
        }
        _ => return None,
    };
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = grant.as_ref()
    else {
        return None;
    };
    let operation = single_operation(body)?;
    let grant = if matches!(operation, ir::Operation::AddMana { .. }) {
        if !super::unannounced(announcement) || !super::unrestricted_activation(limits) {
            return None;
        }
        super::mana::activated(cost, limits, body, None)?
    } else {
        activation::ordinary(cost, limits, announcement, operation, None)?
    };
    let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
    selector.permanent_types.clear();
    Some(crate::compiler_granted_ability::attached_with_ability(
        selector, card_type, subtype, colorless, grant,
    ))
}

pub(super) fn coalesced_static(
    mut ability: &ir::Ability,
    source_type: Option<PermanentType>,
    aura_host: Option<super::aura::Host>,
) -> Option<Vec<Lowered>> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
    } = ability
    else {
        return None;
    };
    if changes.len() < 2 {
        return None;
    }
    match objects {
        ir::ObjectSet::One(ir::ObjectRef::AttachedTo(object))
            if matches!(object.as_ref(), ir::ObjectRef::Source) =>
        {
            let host = aura_host?;
            if let Some(lowered) = super::combat_rules::coalesced_attached(host, changes) {
                return Some(lowered);
            }
            if let Some((last, first)) = changes.split_last()
                && (matches!(
                    last,
                    ir::Change::AllCreatureTypes
                        | ir::Change::Subtypes(ir::SubtypeEdit::Replace(
                            ir::SubtypeReplacement::Creature(_)
                        ))
                ) || matches!(last, ir::Change::Subtypes(ir::SubtypeEdit::Add(subtypes)) if subtypes.iter().all(|subtype| super::added_creature_type_name(subtype).is_some())))
            {
                return Some(vec![
                    host.continuous(first)?,
                    host.continuous(std::slice::from_ref(last))?,
                ]);
            }
            let (first, rest) = changes.split_first()?;
            if !matches!(
                first,
                ir::Change::SetController(ir::PlayerRef::AbilityController)
            ) {
                return None;
            }
            Some(vec![
                host.continuous(std::slice::from_ref(first))?,
                host.continuous(rest)?,
            ])
        }
        ir::ObjectSet::One(ir::ObjectRef::Source) => {
            let mut remaining = changes.as_slice();
            let mut lowered = Vec::new();
            while let Some((change, tail)) = remaining.split_first() {
                if let Some(combined) = remaining.get(..2).and_then(super::combat_rules::source) {
                    lowered.push(combined);
                    remaining = &remaining[2..];
                    continue;
                }
                let change = std::slice::from_ref(change);
                lowered.push(
                    source_static(change, source_type)
                        .or_else(|| super::static_rules::source(change))
                        .or_else(|| super::combat_rules::source(change))?,
                );
                remaining = tail;
            }
            Some(lowered)
        }
        ir::ObjectSet::Zone { .. }
            if changes
                .iter()
                .all(|change| matches!(change, ir::Change::Pump { .. })) =>
        {
            changes
                .iter()
                .map(|change| continuous(objects, std::slice::from_ref(change), None))
                .collect()
        }
        _ => None,
    }
}

pub(super) fn source_static(
    changes: &[ir::Change],
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use ir::{Change, ObjectAction, ObjectFilter, RuleChange};
    match changes {
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Block(ObjectFilter::Any)))] => {
            Some(crate::compiler_static::source_cant_block())
        }
        [
            Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] if source_type == Some(PermanentType::Creature) => {
            let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
            selector.object_relation = StaticObjectRelation::Source;
            Some((
                crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                    power: *power,
                    toughness: *toughness,
                    selector,
                    keyword: None,
                }),
                "static.modify_power_toughness_source",
                "continuous.static_power_toughness",
            ))
        }
        [
            Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            }),
        ] => Some(crate::compiler_static::source_must_attack()),
        [
            Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::BeBlocked(ObjectFilter::Any),
                amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            }),
        ] => Some(crate::compiler_static_required_blocking::source_must_be_blocked()),
        [
            Change::Rule(RuleChange::RequireCombat {
                action: ObjectAction::BeBlocked(ObjectFilter::CardType(CardType::Creature)),
                amount: ir::RequirementAmount::Each,
            }),
        ] => Some(crate::compiler_static::source_must_be_blocked_by_all_able()),
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Block(ObjectFilter::Not(allowed))))] => {
            let ObjectFilter::AllOf(filters) = allowed.as_ref() else {
                return None;
            };
            let ([
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::HasKeyword(keyword),
            ]
            | [
                ObjectFilter::HasKeyword(keyword),
                ObjectFilter::CardType(CardType::Creature),
            ]) = filters.as_slice()
            else {
                return None;
            };
            (granted_flag(keyword)? == crate::GrantedKeyword::Flying)
                .then(crate::compiler_static_flying_only::block_only_flying)
        }
        [Change::GrantKeyword(keyword)] if source_type == Some(PermanentType::Creature) => {
            let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
            selector.object_relation = StaticObjectRelation::Source;
            Some((
                crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                    power: 0,
                    toughness: 0,
                    selector,
                    keyword: Some(granted_flag(keyword)?),
                }),
                "static.grant_keyword_source",
                "continuous.static_keyword",
            ))
        }
        _ => None,
    }
}

pub(super) fn continuous(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    printed_clause: Option<&str>,
) -> Option<Lowered> {
    if let [ir::Change::LosesAbility(term)] = changes
        && matches!(
            objects.battlefield_filter(),
            Some(ir::ObjectFilter::CardType(CardType::Creature))
        )
    {
        return Some((
            crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: crate::compiler_static_selected::global_creature_selector(),
                effects: vec![StaticPermanentEffect::RemoveKeyword(
                    super::super::keywords::removed_flag(term)?,
                )],
            }),
            "static.global_permanent_effect",
            "continuous.global_permanent_effect",
        ));
    }
    if let Some(lowered) = super::attached_grants::legendary_bands(objects, changes) {
        return Some(lowered);
    }
    if let [ir::Change::GrantAbility(granted)] = changes
        && let Some(lowered) = object_set_upkeep_grant(objects, granted)
            .or_else(|| artifact_mana_grant(objects, granted, printed_clause?))
    {
        return Some(lowered);
    }
    if let [ir::Change::GrantAbility(granted)] = changes
        && let Some(lowered) = super::attached_grants::battlefield(objects, granted, printed_clause)
    {
        return Some(lowered);
    }
    if let [ir::Change::GrantAbility(granted)] = changes
        && let ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Outlast,
            cost: Some(cost),
            amount: None,
            filter: None,
        } = granted.as_ref()
    {
        return Some(crate::compiler_outlast::grant(
            battlefield_selector(objects)?,
            crate::compiler_outlast::outlast(super::mechanics::explicit_zero_cost(cost)?),
        ));
    }
    if let [ir::Change::GrantAbility(granted)] = changes
        && matches!(
            granted.as_ref(),
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Melee,
                cost: None,
                amount: None,
                filter: None,
            }
        )
    {
        return Some(crate::compiler_triggers::melee::grant(
            battlefield_selector(objects)?,
        ));
    }
    if let [ir::Change::GrantKeyword(keyword)] = changes
        && let Some(counter) = countered_controlled_creatures(objects)
    {
        return crate::compiler_countered_creatures::keyword_grant(counter, granted_flag(keyword)?);
    }
    let (power, toughness, keyword, pumps) = match changes {
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] => (*power, *toughness, None, true),
        [ir::Change::GrantKeyword(keyword)] => (0, 0, Some(granted_flag(keyword)?), false),
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            ir::Change::GrantKeyword(keyword),
        ] => (*power, *toughness, Some(granted_flag(keyword)?), true),
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            ir::Change::GrantAbility(granted),
        ] if super::attached_grants::is_unparameterized(granted, ir::Mechanic::Banding) => (
            *power,
            *toughness,
            Some(crate::GrantedKeyword::Banding),
            true,
        ),
        _ => return None,
    };
    let mut selector = battlefield_selector_with_subtype_union(objects)?;
    let each_other_subtypes = pumps
        && printed_clause.is_some_and(|clause| order_each_other_subtypes(&mut selector, clause));
    if selector.subtypes.len() > 1 && !each_other_subtypes {
        return None;
    }
    let mut creatures = crate::compiler_static_selected::global_creature_selector();
    let global_creatures = selector == creatures;
    creatures.controller = StaticControllerScope::SourceController;
    if !pumps && let Some(keyword) = keyword {
        let other_controlled_permanents = selector.permanent_types.is_empty()
            && selector.subtypes.is_empty()
            && selector.object_relation == StaticObjectRelation::OtherThanSource
            && selector.controller == StaticControllerScope::SourceController;
        let grant = if global_creatures || other_controlled_permanents {
            Some((
                "static.global_permanent_effect",
                "continuous.global_permanent_effect",
            ))
        } else if selector == creatures {
            Some((
                "static.controller_creatures_grant_keyword",
                "continuous.controller_creatures_keyword",
            ))
        } else {
            None
        };
        if let Some((syntax, mechanic)) = grant {
            return Some((
                crate::ability_spec::static_effect_ast(
                    EffectSpec::StaticSelectedPermanentEffects {
                        selector,
                        effects: vec![StaticPermanentEffect::GrantKeyword(keyword)],
                    },
                ),
                syntax,
                mechanic,
            ));
        }
    }
    let (syntax, mechanic) = if each_other_subtypes {
        (
            "static.modify_power_toughness_selected",
            "continuous.each_other_subtype_creature_modifier",
        )
    } else {
        modifier_presentation(
            &selector,
            global_creatures,
            pumps,
            keyword.is_some(),
            printed_clause,
        )
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
            power,
            toughness,
            selector,
            keyword,
        }),
        syntax,
        mechanic,
    ))
}

pub(super) fn enchanted_players_creatures(
    host: aura::Host,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    if !matches!(host, aura::Host::Player) {
        return None;
    }
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::EnchantedBy(source))),
    ]
    | [
        Filter::ControlledBy(PlayerSet::One(PlayerRef::EnchantedBy(source))),
        Filter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), ObjectRef::Source) {
        return None;
    }
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes
    else {
        return None;
    };
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.controller = StaticControllerScope::EnchantedPlayer;
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
            power: *power,
            toughness: *toughness,
            selector,
            keyword: None,
        }),
        "static.modify_power_toughness_enchanted_player",
        "continuous.static_power_toughness",
    ))
}

fn object_set_upkeep_grant(objects: &ir::ObjectSet, ability: &ir::Ability) -> Option<Lowered> {
    use crate::{AbilityAst, ResolutionPaymentCostSpec, ResolutionPaymentOutcome};
    use ir::{ObjectFilter, ObjectKind, ObjectSet};
    if !matches!(
        objects,
        ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: ObjectFilter::CardType(CardType::Artifact),
        }
    ) {
        return None;
    }
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let grant = super::payment::upkeep(event, announcement, body)?;
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &grant.0
    else {
        return None;
    };
    if !matches!(
        &trigger.resolution_payment,
        Some(payment) if payment.effect_on == ResolutionPaymentOutcome::Declined
            && matches!(payment.cost, ResolutionPaymentCostSpec::Fixed(_))
    ) || !matches!(
        effects.as_slice(),
        [EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
    ) {
        return None;
    }
    Some(crate::compiler_granted_ability::object_set_grant(
        battlefield_selector(objects)?,
        grant,
    ))
}

fn artifact_mana_grant(
    objects: &ir::ObjectSet,
    ability: &ir::Ability,
    printed_clause: &str,
) -> Option<Lowered> {
    if !matches!(
        objects.battlefield_filter()?,
        ir::ObjectFilter::CardType(CardType::Artifact)
    ) {
        return None;
    }
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    if !super::unannounced(announcement)
        || !super::unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
        || !matches!(
            super::single_operation(body)?,
            ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana: ir::ManaProduction::Amount {
                    amount: ir::Expr::Constant(1),
                    ..
                },
                restriction: None,
            }
        )
    {
        return None;
    }
    Some(crate::compiler_granted_ability::object_set_grant(
        battlefield_selector(objects)?,
        super::mana::activated(cost, limits, body, Some(printed_clause))?,
    ))
}

// Oracle Grammar normalizes an any-of set, while rules-text presentation retains
// the printed list order. Only reorder when the exact typed set is present.
fn order_each_other_subtypes(selector: &mut StaticPermanentSelector, clause: &str) -> bool {
    if selector.permanent_types != [PermanentType::Creature]
        || selector.controller != StaticControllerScope::SourceController
        || selector.object_relation != StaticObjectRelation::OtherThanSource
        || selector.subtypes.len() < 2
        || !selector.excluded_permanent_types.is_empty()
        || selector.supertype.is_some()
        || selector.color.is_some()
        || selector.color_negated
        || selector.tapped.is_some()
        || selector.source_tapped.is_some()
        || selector.with_counter.is_some()
        || selector.attacking
        || selector.blocking
    {
        return false;
    }
    let Some(rest) = clause.strip_prefix("Each other creature you control that's a ") else {
        return false;
    };
    let Some((list, _)) = rest.split_once(" gets ") else {
        return false;
    };
    let list = list.replace(", or ", ", ").replace(" or ", ", ");
    let names = list.split(", ").collect::<Vec<_>>();
    if names.len() != selector.subtypes.len()
        || names
            .iter()
            .any(|name| !selector.subtypes.iter().any(|kind| kind == name))
    {
        return false;
    }
    let mut ordered = names
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let mut sorted = ordered.clone();
    sorted.sort();
    sorted.dedup();
    if sorted.len() != selector.subtypes.len() {
        return false;
    }
    selector.subtypes = std::mem::take(&mut ordered);
    true
}

fn modifier_presentation(
    selector: &StaticPermanentSelector,
    global_creatures: bool,
    pumps: bool,
    grants: bool,
    printed_clause: Option<&str>,
) -> (&'static str, &'static str) {
    if pumps
        && !grants
        && selector.permanent_types == [PermanentType::Creature]
        && selector.controller == StaticControllerScope::SourceController
        && selector.object_relation == StaticObjectRelation::EnchantedByAnyAura
    {
        return (
            "static.modify_enchanted_creatures_you_control",
            "continuous.enchanted_creature_bonus",
        );
    }
    if let Some(clause) = printed_clause {
        if let [subtype] = selector.subtypes.as_slice() {
            let other_creatures = crate::compiler_aura::tribal_selector(subtype, true);
            let mut other_permanents = other_creatures.clone();
            other_permanents.permanent_types.clear();
            let mut subtype_creatures = other_creatures.clone();
            subtype_creatures.object_relation = StaticObjectRelation::Any;
            let mut subtype_permanents = other_permanents.clone();
            subtype_permanents.object_relation = StaticObjectRelation::Any;
            // The leading quantifier affects the rendered wording. The selector
            // already expresses the set of recipients.
            let universal = clause.starts_with("All ");
            if !pumps && selector == &other_creatures {
                return (
                    "static.other_subtype_creatures_grant_keyword",
                    "continuous.static_power_toughness_keyword",
                );
            }
            if !pumps && universal && selector == &subtype_creatures {
                return (
                    "static.grant_keyword_subtype",
                    "continuous.static_power_toughness_all_subtype_creatures",
                );
            }
            if !pumps && universal && selector == &subtype_permanents {
                return (
                    "static.grant_keyword_subtype",
                    "continuous.static_power_toughness_all_subtype",
                );
            }
            if pumps && !grants && selector == &subtype_creatures {
                return (
                    "static.modify_power_toughness_subtype",
                    if universal {
                        "continuous.static_power_toughness_all_subtype"
                    } else {
                        "continuous.static_power_toughness"
                    },
                );
            }
            if pumps && grants && (selector == &other_permanents || selector == &other_creatures) {
                return (
                    "static.modify_power_toughness_subtype_grant_keyword",
                    if selector == &other_creatures {
                        "continuous.static_power_toughness_keyword_subtype_creatures"
                    } else {
                        "continuous.static_power_toughness_keyword"
                    },
                );
            }
        }
        let other_controlled_subtype_creatures = selector.controller
            == StaticControllerScope::SourceController
            && selector.object_relation == StaticObjectRelation::OtherThanSource
            && selector.permanent_types == [PermanentType::Creature]
            && !selector.subtypes.is_empty();
        if !(pumps || other_controlled_subtype_creatures) {
            return ("static.grant_keyword_selected", "continuous.static_keyword");
        }
    }
    (
        "static.modify_power_toughness_selected",
        modifier_mechanic(selector, global_creatures, pumps, grants),
    )
}

pub(super) fn countered_controlled_creatures(objects: &ir::ObjectSet) -> Option<CounterKind> {
    use ir::ObjectFilter as Filter;
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let mut creature = false;
    let mut controlled = false;
    let mut counter_kind = None;
    for filter in filters {
        match filter {
            Filter::CardType(CardType::Creature) if !creature => creature = true,
            Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                if !controlled =>
            {
                controlled = true;
            }
            Filter::Counters {
                comparison: ir::Comparison::Greater,
                kind: Some(kind),
                value: ir::Expr::Constant(0),
            } if counter_kind.is_none() => counter_kind = Some(counter(kind)?),
            _ => return None,
        }
    }
    if creature && controlled {
        counter_kind
    } else {
        None
    }
}

fn modifier_mechanic(
    selector: &StaticPermanentSelector,
    global_creatures: bool,
    pumps: bool,
    grants: bool,
) -> &'static str {
    if global_creatures {
        return "continuous.static_power_toughness_all_creatures";
    }
    if selector.controller == StaticControllerScope::Any && !selector.subtypes.is_empty() {
        let creatures = selector.permanent_types == [PermanentType::Creature];
        return match (selector.object_relation, creatures, pumps, grants) {
            (StaticObjectRelation::Any, true, false, true) => {
                "continuous.static_power_toughness_all_subtype_creatures"
            }
            (StaticObjectRelation::Any, _, _, _) => "continuous.static_power_toughness_all_subtype",
            (StaticObjectRelation::OtherThanSource, true, true, true) => {
                "continuous.static_power_toughness_keyword_subtype_creatures"
            }
            (StaticObjectRelation::OtherThanSource, _, _, true) => {
                "continuous.static_power_toughness_keyword"
            }
            (StaticObjectRelation::OtherThanSource, true, true, false) => {
                "continuous.static_power_toughness_other_subtype_creatures"
            }
            _ => "continuous.static_power_toughness",
        };
    }
    if !pumps && selector.color.is_some() {
        return "continuous.static_keyword";
    }
    "continuous.static_power_toughness"
}

pub(super) fn battlefield_selector(objects: &ir::ObjectSet) -> Option<StaticPermanentSelector> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    permanent_selector(filter)
}

fn battlefield_selector_with_subtype_union(
    objects: &ir::ObjectSet,
) -> Option<StaticPermanentSelector> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    permanent_selector_impl(filter, true)
}

pub(super) fn permanent_selector(filter: &ir::ObjectFilter) -> Option<StaticPermanentSelector> {
    permanent_selector_impl(filter, false)
}

fn permanent_selector_impl(
    filter: &ir::ObjectFilter,
    allow_subtype_union: bool,
) -> Option<StaticPermanentSelector> {
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.permanent_types.clear();
    let filters = match filter {
        ir::ObjectFilter::AllOf(filters) => filters,
        filter => std::slice::from_ref(filter),
    };
    for filter in filters {
        apply_filter(&mut selector, filter, allow_subtype_union)?;
    }
    Some(selector)
}

fn apply_filter(
    selector: &mut StaticPermanentSelector,
    filter: &ir::ObjectFilter,
    allow_subtype_union: bool,
) -> Option<()> {
    use ir::ObjectFilter as Filter;
    match filter {
        Filter::Any => {}
        Filter::CardType(kind) if selector.permanent_types.is_empty() => {
            selector
                .permanent_types
                .push(target_move::permanent_type(kind)?);
        }
        Filter::AnyOf(filters) if filters.len() > 1 => {
            if allow_subtype_union
                && filters
                    .iter()
                    .all(|filter| matches!(filter, Filter::Subtype(_)))
                && selector.subtypes.is_empty()
            {
                for filter in filters {
                    let Filter::Subtype(kind) = filter else {
                        return None;
                    };
                    let name = tokens::creature_subtype(kind)?.to_owned();
                    if selector.subtypes.contains(&name) {
                        return None;
                    }
                    selector.subtypes.push(name);
                }
            } else if selector.permanent_types.is_empty() {
                for filter in filters {
                    let kind = target_move::type_filter(filter)?;
                    if selector.permanent_types.contains(&kind) {
                        return None;
                    }
                    selector.permanent_types.push(kind);
                }
            } else {
                return None;
            }
        }
        Filter::Subtype(kind) if selector.subtypes.is_empty() => {
            selector
                .subtypes
                .push(tokens::creature_subtype(kind)?.to_owned());
        }
        Filter::Supertype(kind) if selector.supertype.is_none() => {
            selector.supertype = Some(match kind {
                SuperType::Legendary => crate::Supertype::Legendary,
                SuperType::Snow => crate::Supertype::Snow,
                SuperType::Basic | SuperType::Ongoing | SuperType::World => return None,
            });
        }
        Filter::Color(kind)
            if selector.color.is_none() && !matches!(kind, ir::ManaColor::Colorless) =>
        {
            selector.color = Some(color(kind)?);
        }
        Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            if selector.controller == StaticControllerScope::Any =>
        {
            selector.controller = StaticControllerScope::SourceController;
        }
        Filter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
            if selector.controller == StaticControllerScope::Any =>
        {
            selector.controller = StaticControllerScope::OpponentOfSourceController;
        }
        Filter::Not(filter) => return apply_exclusion(selector, filter),
        Filter::State(ir::ObjectState::Enchanted)
            if selector.object_relation == StaticObjectRelation::Any =>
        {
            selector.object_relation = StaticObjectRelation::EnchantedByAnyAura;
        }
        Filter::Tapped if selector.tapped.is_none() => selector.tapped = Some(true),
        Filter::Attacking => selector.attacking = true,
        Filter::Blocking => selector.blocking = true,
        _ => return None,
    }
    Some(())
}

fn apply_exclusion(
    selector: &mut StaticPermanentSelector,
    filter: &ir::ObjectFilter,
) -> Option<()> {
    use ir::ObjectFilter as Filter;
    match filter {
        Filter::CardType(_) => {
            let kind = target_move::type_filter(filter)?;
            if selector.excluded_permanent_types.contains(&kind) {
                return None;
            }
            selector.excluded_permanent_types.push(kind);
        }
        Filter::Color(kind) if selector.color.is_none() => {
            selector.color = Some(color(kind)?);
            selector.color_negated = true;
        }
        Filter::SameObject(ir::ObjectRef::Source)
            if selector.object_relation == StaticObjectRelation::Any =>
        {
            selector.object_relation = StaticObjectRelation::OtherThanSource;
        }
        Filter::SameObject(ir::ObjectRef::Source)
            if selector.object_relation == StaticObjectRelation::Nontoken =>
        {
            selector.object_relation = StaticObjectRelation::OtherNontokenThanSource;
        }
        Filter::Token if selector.object_relation == StaticObjectRelation::Any => {
            selector.object_relation = StaticObjectRelation::Nontoken;
        }
        Filter::Token if selector.object_relation == StaticObjectRelation::OtherThanSource => {
            selector.object_relation = StaticObjectRelation::OtherNontokenThanSource;
        }
        Filter::Tapped if selector.tapped.is_none() => selector.tapped = Some(false),
        _ => return None,
    }
    Some(())
}

pub(super) fn entry_counters(body: &ir::Program, clause: Option<&str>) -> Option<Lowered> {
    let (counter, amount) = entry_counter_operands(body)?;
    if let Some(lowered) = super::entry_counters::prospective(counter, amount) {
        return Some(lowered);
    }
    let (effect, syntax, mechanic) = match amount {
        ir::Expr::Constant(count) if u32::try_from(*count).is_ok() => (
            EffectSpec::EntersWithCounters {
                counter,
                count: crate::EntryCounterAmount::Expression(NumberExpr::Constant(*count)),
            },
            "static.enters_with_counters",
            "replacement.entry_counters",
        ),
        ir::Expr::CastX(ir::ObjectRef::Source) => (
            EffectSpec::EntersWithVariableCounters { counter },
            "static.enters_with_variable_counters",
            "replacement.entry_variable_counters",
        ),
        ir::Expr::CountObjects(_) => {
            return counted_graveyard_entry(counter, amount, clause?);
        }
        _ => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(effect),
        syntax,
        mechanic,
    ))
}

fn counted_graveyard_entry(
    counter: CounterKind,
    amount: &ir::Expr,
    clause: &str,
) -> Option<Lowered> {
    let card_type = super::object_count::single_graveyard_type(amount)?;
    let mechanic = match (
        clause.starts_with("Undergrowth — "),
        clause.contains(" equal to the number of "),
    ) {
        (true, false) => "undergrowth.entry",
        (true, true) => "undergrowth.entry_number",
        (false, false) => "graveyard_count.entry",
        (false, true) => "graveyard_count.entry_number",
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::EntersWithCounters {
            counter,
            count: crate::EntryCounterAmount::Expression(NumberExpr::Extension(
                crate::NumberQuery::GraveyardCardTypeCount(card_type),
            )),
        }),
        "count.graveyard_cards",
        mechanic,
    ))
}

pub(super) fn entry_counter_operands(body: &ir::Program) -> Option<(CounterKind, &ir::Expr)> {
    let ir::Operation::ModifyEvent {
        change: ir::EventChange::AddCounters { kind, amount },
    } = single_operation(body)?
    else {
        return None;
    };
    Some((counter(kind)?, amount))
}

pub(in crate::compiler::oracle_grammar) fn counter(kind: &OracleCounter) -> Option<CounterKind> {
    use CounterName as Name;
    use OracleCounter::{Named, PowerToughness};
    Some(match kind {
        PowerToughness(1, 1) => CounterKind::PlusOnePlusOne,
        PowerToughness(2, 2) => CounterKind::PlusTwoPlusTwo,
        PowerToughness(1, 0) => CounterKind::PlusOnePlusZero,
        PowerToughness(0, 1) => CounterKind::PlusZeroPlusOne,
        PowerToughness(2, 0) => CounterKind::PlusTwoPlusZero,
        PowerToughness(0, 2) => CounterKind::PlusZeroPlusTwo,
        PowerToughness(1, 2) => CounterKind::PlusOnePlusTwo,
        PowerToughness(-1, -1) => CounterKind::MinusOneMinusOne,
        PowerToughness(-2, -2) => CounterKind::MinusTwoMinusTwo,
        PowerToughness(0, -1) => CounterKind::MinusZeroMinusOne,
        PowerToughness(0, -2) => CounterKind::MinusZeroMinusTwo,
        Named(Name::AgeCounter) => CounterKind::Age,
        Named(Name::ArrowCounter) => CounterKind::Arrow,
        Named(Name::CarrionCounter) => CounterKind::Carrion,
        Named(Name::ChargeCounter) => CounterKind::Charge,
        Named(Name::CorpseCounter) => CounterKind::Corpse,
        Named(Name::CreditCounter) => CounterKind::Credit,
        Named(Name::CrystalCounter) => CounterKind::Crystal,
        Named(Name::CubeCounter) => CounterKind::Cube,
        Named(Name::DepletionCounter) => CounterKind::Depletion,
        Named(Name::DoomCounter) => CounterKind::Doom,
        Named(Name::DoubleStrikeCounter) => CounterKind::DoubleStrike,
        Named(Name::FadeCounter) => CounterKind::Fade,
        Named(Name::FuseCounter) => CounterKind::Fuse,
        Named(Name::HealingCounter) => CounterKind::Healing,
        Named(Name::HungerCounter) => CounterKind::Hunger,
        Named(Name::IceCounter) => CounterKind::Ice,
        Named(Name::InfectionCounter) => CounterKind::Infection,
        Named(Name::JavelinCounter) => CounterKind::Javelin,
        Named(Name::KiCounter) => CounterKind::Ki,
        Named(Name::LevelCounter) => CounterKind::Level,
        Named(Name::LifelinkCounter) => CounterKind::Lifelink,
        Named(Name::LoreCounter) => CounterKind::Lore,
        Named(Name::LoyaltyCounter) => CounterKind::Loyalty,
        Named(Name::MireCounter) => CounterKind::Mire,
        Named(Name::MusicCounter) => CounterKind::Music,
        Named(Name::NetCounter) => CounterKind::Net,
        Named(Name::OilCounter) => CounterKind::Oil,
        Named(Name::OreCounter) => CounterKind::Ore,
        Named(Name::PageCounter) => CounterKind::Page,
        Named(Name::ParalyzationCounter) => CounterKind::Paralyzation,
        Named(Name::PinCounter) => CounterKind::Pin,
        Named(Name::PlagueCounter) => CounterKind::Plague,
        Named(Name::ReachCounter) => CounterKind::Reach,
        Named(Name::SleightCounter) => CounterKind::Sleight,
        Named(Name::SporeCounter) => CounterKind::Spore,
        Named(Name::StorageCounter) => CounterKind::Storage,
        Named(Name::StunCounter) => CounterKind::Stun,
        Named(Name::TideCounter) => CounterKind::Tide,
        Named(Name::TimeCounter) => CounterKind::Time,
        Named(Name::TrampleCounter) => CounterKind::Trample,
        Named(Name::VerseCounter) => CounterKind::Verse,
        Named(Name::VitalityCounter) => CounterKind::Vitality,
        Named(Name::WindCounter) => CounterKind::Wind,
        _ => return None,
    })
}
