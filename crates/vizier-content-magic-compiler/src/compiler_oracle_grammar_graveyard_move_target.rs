//! Graveyard targets for direct relocation.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};

use crate::{
    AbilityAst, AbilityZone, ManaColor, PermanentType, SourceTapCondition,
    TargetSpecPredicate as Predicate, TriggerControllerScope, TriggerStep, ability_spec,
    compiler_triggers,
};

use super::super::{
    Lowered, color, conditions, graveyard_triggers, target_domain, targeted_graveyard_return,
    zone_triggers,
};
use super::{
    card_in_any_graveyard, controller_graveyard, permanent_subtype, permanent_type,
    permanent_type_alternatives, zone_card_type_name,
};

pub(in crate::compiler::oracle_grammar) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{EventSpec, PlayerRef, PlayerSet, TurnPoint};
    let death = zone_triggers::is_source_death(event);
    let upkeep = matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    );
    if !death && !upkeep {
        return None;
    }
    let (AbilityAst::SpellEffects(spell), _, mechanic) =
        targeted_graveyard_return(announcement, operation)
            .or_else(|| super::return_bounded_targets(announcement, operation))?
    else {
        return None;
    };
    let bounded = spell
        .targets
        .iter()
        .any(|target| target.minimum < target.maximum);
    let (mut ast, syntax) = if death {
        (
            compiler_triggers::source_zone_change_effects_ast(
                Some(AbilityZone::Battlefield),
                Some(AbilityZone::Graveyard),
                spell.effects,
            ),
            if bounded {
                "trigger.source_dies_bounded_target_return"
            } else {
                "trigger.source_dies_graveyard_target_to_hand"
            },
        )
    } else {
        (
            ability_spec::trigger_ast(
                ability_spec::step_trigger_spec(
                    TriggerStep::Upkeep,
                    TriggerControllerScope::SourceController,
                    SourceTapCondition::Any,
                ),
                spell.effects,
            ),
            if bounded {
                "trigger.controller_upkeep_bounded_target_return"
            } else {
                "trigger.controller_upkeep_graveyard_target_to_hand"
            },
        )
    };
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    *targets = spell.targets;
    Some((ast, syntax, mechanic))
}

pub(super) fn target(target: &ir::TargetSpec) -> Option<Predicate> {
    if !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        return None;
    }
    card_in_any_graveyard(target)
        .or_else(|| controller_graveyard(target))
        .or_else(|| {
            let (scope, filters) = filters(&target.filter)?;
            match (scope, filters.as_slice()) {
                (Scope::Any, [filter]) => Some(Predicate::ZoneCards {
                    zone: AbilityZone::Graveyard,
                    card_types: permanent_type_alternatives(filter)?,
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                }),
                (Scope::Controller, [filter]) => controller_filter(filter),
                (Scope::Controller, [filter, qualifier]) => {
                    controller_conjunction(filter, qualifier)
                        .or_else(|| controller_conjunction(qualifier, filter))
                }
                _ => None,
            }
        })
}

enum Scope {
    Any,
    Controller,
}

fn filters(filter: &ir::ObjectFilter) -> Option<(Scope, Vec<&ir::ObjectFilter>)> {
    use ir::{EventZone, ObjectFilter, PlayerRef, PlayerSet, ZoneScope};
    let ObjectFilter::AllOf(parts) = filter else {
        return Some((Scope::Any, vec![filter]));
    };
    let (scopes, operands): (Vec<_>, Vec<_>) = parts.iter().partition(|part| {
        matches!(
            part,
            ObjectFilter::InZone(ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: PlayerSet::One(PlayerRef::AbilityController),
            })
        )
    });
    (scopes.len() == 1).then_some((Scope::Controller, operands))
}

fn controller_filter(filter: &ir::ObjectFilter) -> Option<Predicate> {
    use ir::ObjectFilter as Filter;
    let zone = AbilityZone::Graveyard;
    if let Some(predicate) = graveyard_triggers::spell_types(filter) {
        return Some(predicate);
    }
    match filter {
        Filter::Subtype(_) => Some(Predicate::SourceControllerZoneCardsWithAnySubtype {
            zone,
            subtypes: vec![subtype(filter)?],
        }),
        Filter::Color(value) => Some(Predicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types: Vec::new(),
            colors: vec![color(value).filter(|color| *color != ManaColor::Colorless)?],
        }),
        Filter::AnyOf(choices) if choices.len() > 1 => {
            if let Some(subtypes) = choices.iter().map(subtype).collect::<Option<Vec<_>>>() {
                return Some(Predicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes });
            }
            Some(Predicate::SourceControllerZoneCardTypes {
                zone,
                card_types: choices.iter().map(card_type_name).collect::<Option<_>>()?,
            })
        }
        _ => None,
    }
}

fn controller_conjunction(
    filter: &ir::ObjectFilter,
    qualifier: &ir::ObjectFilter,
) -> Option<Predicate> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter as Filter, Property};
    let zone = AbilityZone::Graveyard;
    if let Filter::Property {
        property: Property::ManaValue,
        test:
            NumberTest::Compare {
                comparison: Comparison::LessOrEqual,
                value: Expr::Constant(maximum),
            },
    } = qualifier
    {
        let maximum_mana_value = u32::try_from(*maximum).ok()?;
        let card_types = if matches!(filter, Filter::AnyOf(types) if conditions::is_permanent_card_union(types))
        {
            PermanentType::ALL.to_vec()
        } else {
            permanent_type_alternatives(filter)?
        };
        return Some(Predicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        });
    }
    let Filter::CardType(kind) = filter else {
        return None;
    };
    let card_types = vec![permanent_type(kind)?];
    let colors = match qualifier {
        Filter::Color(value) => vec![color(value)?],
        Filter::AnyOf(colors) if colors.len() > 1 => colors
            .iter()
            .map(|part| match part {
                Filter::Color(value) => color(value),
                _ => None,
            })
            .collect::<Option<_>>()?,
        _ => return None,
    };
    (!colors.contains(&ManaColor::Colorless)).then_some(
        Predicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        },
    )
}

fn card_type_name(filter: &ir::ObjectFilter) -> Option<String> {
    let ir::ObjectFilter::CardType(kind) = filter else {
        return None;
    };
    zone_card_type_name(kind)
}

fn subtype(filter: &ir::ObjectFilter) -> Option<String> {
    let ir::ObjectFilter::Subtype(kind) = filter else {
        return None;
    };
    if matches!(kind, SubType::Arcane) {
        Some("Arcane".to_owned())
    } else {
        permanent_subtype(kind)
    }
}
