//! Resolution-time value choices consumed by a continuous effect.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AdditionalCostExtension, AdditionalCostSpec, CounterKind, GrantedKeyword, TextWordDomain,
};

use super::{
    Lowered, activation, aura, creature_permanent, first_target, mechanics, payment, permanents,
    single_operation, single_target, target_domain, unannounced,
};

pub(super) fn chosen_creature_type_pump(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Change, ObjectFilter as Filter, Operation};

    if !unannounced(announcement) {
        return None;
    }
    let (ir::ValueKind::CreatureType, terms, operation) = controlled_choice(body)? else {
        return None;
    };
    if terms.ordered || !exactly(terms, 1) || !terms.options.is_empty() {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: Filter::AllOf(filters),
            }),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    if filters.len() != 3
        || !filters.iter().any(controller_filter)
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::Chosen(ir::ValueKind::CreatureType)))
    {
        return None;
    }
    let (
        Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        remaining,
    ) = changes.split_first()?
    else {
        return None;
    };
    let keyword = match remaining {
        [] => None,
        [Change::GrantKeyword(keyword)] => Some(super::super::keywords::granted_flag(keyword)?),
        _ => return None,
    };
    Some(crate::compiler_chosen_type_pump::temporary_pump(
        *power, *toughness, keyword,
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if let Some(choice) = target_counter_choice(cost, limits, announcement, body) {
        return Some(choice);
    }
    let (kind, terms, operation) = controlled_choice(body)?;
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };

    match (kind, duration, changes.as_slice()) {
        (
            ir::ValueKind::Ability,
            ir::Duration::EndOfTurn,
            [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
                ir::Change::ChosenAbility,
            ],
        ) if unannounced(announcement)
            && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
            && !terms.ordered
            && exactly(terms, 1) =>
        {
            let activation = activation::fixed_activation(cost, limits)?;
            let keywords = terms
                .options
                .iter()
                .map(grantable_choice)
                .collect::<Option<Vec<_>>>()?;
            crate::compiler_keyword_choice::source_keyword_choice(
                activation, *power, *toughness, keywords,
            )
        }
        (
            ir::ValueKind::CreatureType,
            ir::Duration::EndOfTurn,
            [
                ir::Change::ChosenType {
                    kind: ir::ValueKind::CreatureType,
                    mode: ir::ChangeMode::Set,
                },
            ],
        ) if unannounced(announcement)
            && !terms.ordered
            && terms.options.is_empty()
            && exactly(terms, 1) =>
        {
            let attached = match objects {
                ir::ObjectSet::One(ir::ObjectRef::Source) => false,
                ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(host))
                    if matches!(host.as_ref(), ir::ObjectRef::Source)
                        && aura_host.is_some_and(aura::Host::creature) =>
                {
                    true
                }
                _ => return None,
            };
            let (activation, additional) = activation::fixed_cost(cost, limits)?;
            Some(crate::compiler_chosen_creature_type::activation(
                activation,
                additional.into_iter().collect(),
                attached,
            ))
        }
        (
            ir::ValueKind::Color,
            ir::Duration::Indefinite,
            [
                ir::Change::ChosenColor {
                    mode: ir::ChangeMode::Set,
                },
            ],
        ) if first_target(objects)
            && !terms.ordered
            && exactly(terms, 1)
            && matches!(terms.options.as_slice(),
                [ir::Operand::Term { family, form, operands }]
                    if family == "ChoosableColor" && form == "AnyColor" && operands.is_empty()) =>
        {
            let target = permanent_target(announcement)?;
            if !controller_filter(&target.filter) {
                return None;
            }
            let activation = activation::fixed_activation(cost, limits)?;
            Some(crate::compiler_activated_color::target_color_choice(
                activation,
            ))
        }
        (
            ir::ValueKind::ColorWord,
            ir::Duration::Indefinite,
            [replace, ir::Change::GrantAbility(granted)],
        ) if first_target(objects)
            && terms.ordered
            && exactly(terms, 2)
            && terms.options.is_empty()
            && word_roles(std::slice::from_ref(replace), TextWordDomain::Color) =>
        {
            let target = permanent_target(announcement)?;
            if !white_enchantment_without_upkeep(&target.filter) {
                return None;
            }
            let ir::Ability::Mechanic {
                mechanic: ir::Mechanic::CumulativeUpkeep,
                cost: Some(upkeep),
                amount: None,
                filter: None,
            } = granted.as_ref()
            else {
                return None;
            };
            let granted = mechanics::mechanic(
                ir::Mechanic::CumulativeUpkeep,
                Some(upkeep),
                None,
                None,
                false,
            )?;
            let activation = activation::fixed_activation(cost, limits)?;
            Some(
                crate::compiler_activated::text_change::word_replacement_and_upkeep(
                    activation, granted,
                ),
            )
        }
        _ => None,
    }
}

fn grantable_choice(option: &ir::Operand) -> Option<GrantedKeyword> {
    let ir::Operand::Ability(ability) = option else {
        return None;
    };
    match ability.as_ref() {
        ir::Ability::Keyword(keyword) => super::super::keywords::granted_flag(keyword),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Banding,
            amount: None,
            cost: None,
            filter: None,
        } => Some(GrantedKeyword::Banding),
        _ => None,
    }
}

fn target_counter_choice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !creature_permanent(single_target(announcement)?) {
        return None;
    }
    let [
        ir::Instruction::ChooseOne {
            decider: ir::PlayerRef::AbilityController,
            options,
            offered: None,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [first, second] = options.as_slice() else {
        return None;
    };
    if counter_option(first)? != CounterKind::PlusZeroPlusOne
        || counter_option(second)? != CounterKind::PlusOnePlusZero
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional
        != Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardChosenCard,
        ))
    {
        return None;
    }
    Some(
        crate::compiler_activated::additional_cost::characteristics::discard_counter_choice(
            activation,
        ),
    )
}

fn counter_option(program: &ir::Program) -> Option<CounterKind> {
    let ir::Operation::PutCounters { placements } = single_operation(program)? else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(objects),
            kind,
            amount: ir::Expr::Constant(1),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    first_target(objects).then(|| permanents::counter(kind))?
}

pub(super) fn optional_source_colors(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Change, CostPart, EventSpec, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::One(PlayerRef::AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            }
        )
    {
        return None;
    }
    let (PlayerRef::AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, paid) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body: choice,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let Operation::ChooseValue {
        choosers: PlayerSet::One(PlayerRef::AbilityController),
        kind: ir::ValueKind::Color,
        terms,
    } = single_operation(choice)?
    else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(paid)?
    else {
        return None;
    };
    (nonempty_color_set(terms)
        && matches!(
            changes.as_slice(),
            [Change::ChosenColor {
                mode: ir::ChangeMode::Set
            }]
        ))
    .then(crate::compiler_triggers::ice::optional_source_colors)
}

fn nonempty_color_set(terms: &ir::ChoiceTerms) -> bool {
    matches!(terms.count, ir::ChoiceCount::AtLeast(ir::Expr::Constant(1)))
        && terms.except.is_empty()
        && terms.options.is_empty()
        && !terms.ordered
        && !terms.secret
        && !terms.unchosen
        && !terms.random
}

pub(super) fn controlled_choice(
    body: &ir::Program,
) -> Option<(&ir::ValueKind, &ir::ChoiceTerms, &ir::Operation)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    kind,
                    terms,
                },
            ..
        },
        ir::Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (terms.except.is_empty() && !terms.secret && !terms.unchosen && !terms.random)
        .then_some((kind, terms, operation))
}

fn exactly(terms: &ir::ChoiceTerms, count: i64) -> bool {
    matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(value)) if value == count)
}

fn permanent_target(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let target = single_target(announcement)?;
    target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    )
    .then_some(target)
}

fn controller_filter(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}

fn white_enchantment_without_upkeep(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as Filter;
    let Filter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 4
        && filters.iter().any(|filter| matches!(filter, Filter::CardType(CardType::Enchantment)))
        && filters.iter().any(|filter| matches!(filter, Filter::Color(ir::ManaColor::White)))
        && filters.iter().any(|filter| matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::HasKeywordFamily(ir::KeywordFamily::CumulativeUpkeep))))
        && filters.iter().any(controller_filter)
}

pub(super) fn chosen_words(body: &ir::Program) -> Option<(TextWordDomain, &ir::Operation)> {
    let (kind, terms, operation) = controlled_choice(body)?;
    if !terms.ordered || !exactly(terms, 2) || !terms.options.is_empty() {
        return None;
    }
    let domain = match kind {
        ir::ValueKind::ColorWord => TextWordDomain::Color,
        ir::ValueKind::BasicLandType => TextWordDomain::BasicLandType,
        _ => return None,
    };
    Some((domain, operation))
}

pub(super) fn word_roles(changes: &[ir::Change], domain: TextWordDomain) -> bool {
    let [ir::Change::ReplaceWord { from, to }] = changes else {
        return false;
    };
    let (family, first, second) = match domain {
        TextWordDomain::Color => (
            "ColorWord",
            "TheFirstChosenColorWord",
            "TheSecondChosenColorWord",
        ),
        TextWordDomain::BasicLandType => (
            "LandTypeWord",
            "TheFirstChosenLandType",
            "TheSecondChosenLandType",
        ),
    };
    let is_role = |operand: &ir::Operand, name| {
        matches!(operand, ir::Operand::Vocabulary { family: word_family, form }
            if word_family == family && form == name)
    };
    is_role(from, first) && is_role(to, second)
}
