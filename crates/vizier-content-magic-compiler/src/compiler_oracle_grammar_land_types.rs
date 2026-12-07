//! Static card type and supertype changes for attached objects and battlefield sets.

use super::{Lowered, first_target, mechanics, single_target, target_domain};
use crate::ability_spec::static_effect_ast;
use crate::compiler_static::land_selector;
use crate::{
    ActivationSpec, AdditionalCostSpec, BasicLandType, EffectSpec, StaticPermanentEffect, Supertype,
};
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, LandType, SuperType},
};

fn replaced_land_types(changes: &[ir::Change]) -> Option<&[LandType]> {
    let [ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))] =
        changes
    else {
        return None;
    };
    Some(types)
}

fn fixed_type(changes: &[ir::Change]) -> Option<BasicLandType> {
    single_basic_type(replaced_land_types(changes)?)
}

fn single_basic_type(types: &[LandType]) -> Option<BasicLandType> {
    let [kind] = types else {
        return None;
    };
    land_type(kind)
}

fn land_type(value: &LandType) -> Option<BasicLandType> {
    match value {
        LandType::Plains => Some(BasicLandType::Plains),
        LandType::Island => Some(BasicLandType::Island),
        LandType::Swamp => Some(BasicLandType::Swamp),
        LandType::Mountain => Some(BasicLandType::Mountain),
        LandType::Forest => Some(BasicLandType::Forest),
        _ => None,
    }
}

pub(super) fn mark_land(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Comparison, EffectSubjects, Instruction, ObjectFilter as Filter, ObjectRef, Operation,
    };
    let target = single_target(announcement)?;
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Land), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(CardType::Land)]) = filters.as_slice()
    else {
        return None;
    };
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let activation = super::activation::fixed_activation(cost, limits)?;
    if activation.timing != crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true) {
        return None;
    }
    let [
        Instruction::Effect {
            operation: place, ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(affected),
                    changes,
                    duration:
                        ir::Duration::WhileMatches {
                            object: ObjectRef::Affected,
                            filter:
                                Filter::Counters {
                                    kind: Some(marker),
                                    comparison: Comparison::Greater,
                                    value: ir::Expr::Constant(0),
                                },
                        },
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, counter, 1) = super::counters::placement(place)? else {
        return None;
    };
    let kind = fixed_type(changes)?;
    if !first_target(objects)
        || !first_target(affected)
        || super::permanents::counter(marker)? != counter
        || !matches!(excluded.as_ref(), Filter::Subtype(subtype)
            if mechanics::basic_land_label(subtype) == Some(kind.oracle_name()))
    {
        return None;
    }
    Some(crate::compiler_land_type::mark_land(
        activation, counter, kind,
    ))
}

pub(super) fn marked_land_cleanup(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EventSpec, EventZone, Expr::Constant, ObjectFilter as Filter, ObjectHistory,
        ObjectRef::Source, ObjectSet, PlayerRef::AbilityController, PlayerSet, SelectionChoice,
    };
    let EventSpec::ZoneChange {
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
        objects: Filter::AllOf(source),
    } = event
    else {
        return None;
    };
    if !super::unannounced(announcement)
        || !matches!(
            source.as_slice(),
            [Filter::OwnedBy(PlayerSet::All), Filter::SameObject(Source)]
                | [Filter::SameObject(Source), Filter::OwnedBy(PlayerSet::All)]
        )
    {
        return None;
    }
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::Indefinite,
        announcement: nested,
        body,
        once: false,
        intervening_if: None,
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !super::unannounced(nested)
        || !matches!(
            event.as_ref(),
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(AbilityController),
            }
        )
    {
        return None;
    }
    let ir::Operation::RemoveCounters { removals } = super::single_operation(body)? else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: AbilityController,
            recipients:
                ir::Recipients::Objects(ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(EventZone::Battlefield),
                    filter: Filter::AllOf(terms),
                }),
            kind: Some(counter),
            amount: ir::CounterAmount::All,
            selection:
                Some(SelectionChoice {
                    count: ir::Count::Exactly(Constant(1)),
                    player: AbilityController,
                }),
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let counter = super::permanents::counter(counter)?;
    let marked = |term: &Filter| {
        matches!(term, Filter::History {
        event: ObjectHistory::CountersPutWith { kind, with: Source }, window: ir::ObjectWindow::ThisGame,
    } if super::permanents::counter(kind) == Some(counter))
    };
    let uncleaned = |term: &Filter| {
        matches!(term, Filter::Not(excluded) if matches!(excluded.as_ref(), Filter::History {
        event: ObjectHistory::CountersRemovedWith { kind, with: Source }, window: ir::ObjectWindow::ThisGame,
    } if super::permanents::counter(kind) == Some(counter)))
    };
    (terms.len() == 3
        && terms.iter().any(marked)
        && terms.iter().any(uncleaned)
        && terms
            .iter()
            .any(|term| matches!(term, Filter::CardType(CardType::Land))))
    .then(|| crate::compiler_land_type::marked_land_cleanup(counter))
}

pub(super) fn activated(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Change, Duration, ObjectFilter as Filter, ObjectRef};
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !first_target(objects)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let filter = &target.filter;
    let land = |f: &Filter| matches!(f, Filter::CardType(CardType::Land));
    let snow = |f: &Filter| matches!(f, Filter::Supertype(SuperType::Snow));
    match (duration, changes.as_slice()) {
        (Duration::Indefinite, [Change::RemoveSupertype(SuperType::Snow)])
            if additional.is_none() =>
        {
            let Filter::AllOf(filters) = filter else {
                return None;
            };
            if filters.len() == 2 && filters.iter().any(land) && filters.iter().any(snow) {
                return Some(crate::compiler_land_type::change_snow(activation, false));
            }
            None
        }
        (Duration::Indefinite, [Change::AddSupertype(SuperType::Snow)]) if additional.is_none() => {
            let Filter::AllOf(filters) = filter else {
                return None;
            };
            if filters.len() == 3
                && filters.iter().any(land)
                && filters
                    .iter()
                    .any(|f| matches!(f, Filter::Supertype(SuperType::Basic)))
                && filters
                    .iter()
                    .any(|f| matches!(f, Filter::Not(inner) if snow(inner)))
            {
                return Some(crate::compiler_land_type::change_snow(activation, true));
            }
            None
        }
        (
            Duration::Indefinite,
            [Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))],
        ) if land(filter) => Some(crate::compiler_land_type::change_indefinitely(
            activation,
            additional.into_iter().collect(),
            single_basic_type(types)?,
        )),
        (
            Duration::WhileOnBattlefield(ObjectRef::Source),
            [Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))],
        ) if additional.is_none() && land(filter) => {
            Some(crate::compiler_land_type::change_until_source_leaves(
                activation,
                single_basic_type(types)?,
            ))
        }
        (
            Duration::UntilNextUntapStep(ir::PlayerRef::ControllerOf(object)),
            [Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))],
        ) if additional.is_none()
            && land(filter)
            && matches!(
                object.as_ref(),
                ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                }
            ) =>
        {
            Some(crate::compiler_land_type::change_until_controller_untap(
                activation,
                single_basic_type(types)?,
            ))
        }
        _ => None,
    }
}

pub(super) fn attached(changes: &[ir::Change]) -> Option<Lowered> {
    let types = replaced_land_types(changes)?;
    if matches!(types, [_, _, ..]) {
        let types = types.iter().map(land_type).collect::<Option<Vec<_>>>()?;
        return crate::compiler_attached_land_types::attached_land_types(
            land_selector(Vec::new(), true),
            &types,
        );
    }
    Some((
        static_effect_ast(EffectSpec::StaticBasicLandType {
            land_type: single_basic_type(types)?,
            selector: land_selector(Vec::new(), true),
            nonbasic_only: false,
        }),
        "static.basic_land_type_attached",
        "continuous.basic_land_type",
    ))
}

pub(super) fn attached_colorless_land(changes: &[ir::Change]) -> Option<Lowered> {
    let [
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
        ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(land_types))),
        ir::Change::SetCardTypes(types),
    ] = changes
    else {
        return None;
    };
    if !colors.is_empty() || !matches!(types.as_slice(), [CardType::Land]) {
        return None;
    }
    let mut selector = crate::compiler_static::attached_selector(crate::PermanentType::Creature);
    selector.permanent_types.clear();
    Some(crate::compiler_granted_ability::forest::colorless_land(
        selector,
        single_basic_type(land_types)?,
    ))
}

pub(super) fn battlefield(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;
    if let Some(lowered) = animate_land(objects, changes) {
        return Some(lowered);
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    if matches!(filter, Filter::CardType(CardType::Land))
        && let [ir::Change::RemoveSupertype(kind)] = changes
    {
        let supertype = match kind {
            SuperType::Legendary => Supertype::Legendary,
            SuperType::Snow => Supertype::Snow,
            SuperType::Basic | SuperType::Ongoing | SuperType::World => return None,
        };
        return Some((
            static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: land_selector(Vec::new(), false),
                effects: vec![StaticPermanentEffect::RemoveSupertype(supertype)],
            }),
            "static.global_supertype",
            "continuous.global_supertype",
        ));
    }
    let land_type = fixed_type(changes)?;
    let (subtypes, nonbasic_only, syntax, mechanic) = match filter {
        Filter::Subtype(kind) => (
            vec![mechanics::basic_land_label(kind)?.to_owned()],
            false,
            "static.basic_land_type_subtype",
            "continuous.basic_land_type",
        ),
        Filter::AllOf(filters)
            if matches!(filters.as_slice(),
                [Filter::CardType(CardType::Land), Filter::Not(basic)]
                | [Filter::Not(basic), Filter::CardType(CardType::Land)]
                    if matches!(basic.as_ref(), Filter::Supertype(SuperType::Basic))) =>
        {
            (
                Vec::new(),
                true,
                "static.nonbasic_land_type",
                "continuous.nonbasic_land_type",
            )
        }
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::StaticBasicLandType {
            land_type,
            selector: land_selector(subtypes, false),
            nonbasic_only,
        }),
        syntax,
        mechanic,
    ))
}

pub(super) fn lingering_artifact_animation(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Vec<Lowered>> {
    use ir::{Change, ObjectFilter as Filter};
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return None;
    };
    if !matches!(filters.as_slice(),
        [Filter::CardType(CardType::Artifact), Filter::Not(excluded)]
        | [Filter::Not(excluded), Filter::CardType(CardType::Artifact)]
            if matches!(excluded.as_ref(), Filter::CardType(CardType::Creature)))
    {
        return None;
    }
    let [
        Change::RemoveAllAbilities,
        Change::AddCardType(CardType::Artifact),
        Change::AddCardType(CardType::Creature),
        Change::SetBasePowerToughness { power, toughness },
    ] = changes
    else {
        return None;
    };
    [power, toughness]
        .into_iter()
        .all(|value| {
            matches!(
                value,
                Some(ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Affected,
                    property: ir::Property::ManaValue,
                    information: ir::Information::CurrentOrLastKnown,
                })
            )
        })
        .then(crate::compiler_artifact_animation::lingering_noncreature_artifact_animation)
}

fn animate_land(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{Change, Expr::Constant, ObjectFilter as Filter};
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    let subtypes = match filter {
        Filter::CardType(CardType::Land) => Vec::new(),
        Filter::Subtype(kind) => vec![mechanics::basic_land_label(kind)?.to_owned()],
        _ => return None,
    };
    let [
        Change::SetBasePowerToughness {
            power: Some(Constant(power)),
            toughness: Some(Constant(toughness)),
        },
        middle @ ..,
        Change::AddCardType(CardType::Creature),
    ] = changes
    else {
        return None;
    };
    let color = match middle {
        [] => None,
        [
            Change::Colors {
                colors,
                mode: ir::ChangeMode::Set,
            },
        ] => {
            let [color] = colors.as_slice() else {
                return None;
            };
            Some(super::color(color)?)
        }
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::StaticAnimateBasicLand {
            power: *power,
            toughness: *toughness,
            color,
            selector: land_selector(subtypes, false),
        }),
        "static.animate_basic_land",
        "continuous.animate_basic_land",
    ))
}
