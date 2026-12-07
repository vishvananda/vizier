//! Bind conditional characteristics and restrictions to the same source or host.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir::{
        self, Ability, Change, Comparison, Condition, Expr, Expr::Constant, ObjectFilter as Filter,
        ObjectRef, ObjectRef::Source, PlayerRef, PlayerSet, RuleChange,
    },
    mtg_types::{CardType, SubType, SuperType},
};

use super::super::{
    Lowered, Source as PrintedSource, aura, characteristics, payment, single_operation,
};

pub(super) fn lower(
    condition: &Condition,
    then: &[Ability],
    otherwise: &[Ability],
    host: Option<aura::Host>,
    source: PrintedSource<'_>,
) -> Option<Lowered> {
    if !otherwise.is_empty() {
        return controller_turn_stats(condition, then, otherwise, source)
            .or_else(|| snow_lands(condition, then, otherwise, host?));
    }
    if let Some(replacement) = skip_turn(condition, then) {
        return Some(replacement);
    }
    let [Change::Rule(RuleChange::Prohibit(action))] =
        static_changes(then, |ref_| matches!(ref_, Source))?
    else {
        return None;
    };
    match (condition, action) {
        (
            Condition::Not(guard),
            ir::ObjectAction::BeTargeted(Filter::OnStack(ir::StackTrait::Spell)),
        ) if combat_history(guard) => {
            Some(crate::compiler_static_restrictions::targeting_after_combat_only())
        }
        (condition, ir::ObjectAction::BeBlocked(Filter::AllOf(blockers)))
            if let Some((PlayerRef::DefendingPlayerOf(source), Filter::AllOf(lands), 1)) =
                control_count(condition)
                && matches!(source.as_ref(), Source)
                && lands.len() == 2
                && snow_land_terms(lands) =>
        {
            let ([Filter::CardType(CardType::Creature), power]
            | [power, Filter::CardType(CardType::Creature)]) = blockers.as_slice()
            else {
                return None;
            };
            let Filter::Property {
                property: ir::Property::Power,
                test:
                    ir::NumberTest::Compare {
                        comparison: Comparison::GreaterOrEqual,
                        value: Constant(minimum_power),
                    },
            } = power
            else {
                return None;
            };
            Some(crate::compiler_static::arctic_foxes::snow_land_blocker_power(*minimum_power))
        }
        _ => None,
    }
}

fn combat_history(condition: &Condition) -> bool {
    let Condition::ObjectMatches {
        object: Source,
        filter: Filter::AnyOf(history),
    } = condition
    else {
        return false;
    };
    let ([
        Filter::State(ir::ObjectState::BlockedThisTurn),
        Filter::Condition(attacked),
    ]
    | [
        Filter::Condition(attacked),
        Filter::State(ir::ObjectState::BlockedThisTurn),
    ]) = history.as_slice()
    else {
        return false;
    };
    matches!(attacked.as_ref(), Condition::Compare {
        left: Expr::EventHistory {
            event, window: ir::HistoryWindow::ThisTurn, measure: ir::HistoryMeasure::Occurrences,
        },
        test: ir::NumberTest::Compare { comparison: Comparison::GreaterOrEqual, value: Constant(1) },
    } if matches!(event.as_ref(), ir::EventSpec::Object {
        event: ir::ObjectEvent::Attacks, objects: Filter::SameObject(ObjectRef::Candidate),
    }))
}

fn skip_turn(condition: &Condition, then: &[Ability]) -> Option<Lowered> {
    if !matches!(
        condition,
        Condition::ObjectMatches {
            object: Source,
            filter: Filter::Tapped
        }
    ) {
        return None;
    }
    let [
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event:
                ir::ReplacementEvent::Player {
                    event: ir::ReplacedPlayerEvent::BeginTurn,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
            body,
        },
    ] = then
    else {
        return None;
    };
    let (PlayerRef::AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, paid) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    (matches!(
        single_operation(body)?,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::Cancel
        }
    ) && matches!(
        single_operation(paid)?,
        ir::Operation::SetTapped {
            objects: ir::ObjectSet::One(Source),
            tapped: false
        }
    ))
    .then(crate::compiler_skip_replacement::skip_turn_while_tapped)
}

fn controller_turn_stats(
    condition: &Condition,
    then: &[Ability],
    otherwise: &[Ability],
    source: PrintedSource<'_>,
) -> Option<Lowered> {
    use crate::{AbilityAst, EffectCondition};
    if !matches!(
        condition,
        Condition::PlayerIsActive(PlayerRef::AbilityController)
    ) {
        return None;
    }
    let guard = EffectCondition::SourceControllerIsActivePlayer;
    let scoped = |abilities, condition| {
        let (power, toughness) = source_stats(abilities)?;
        let (ast, syntax, mechanic) = crate::characteristic_count::definition_ast(
            characteristics::expression(power, source).or_else(|| constant(power))?,
            Some(characteristics::expression(toughness, source).or_else(|| constant(toughness))?),
        );
        let AbilityAst::StaticEffects {
            active_zones,
            effects,
            duration,
        } = ast
        else {
            return None;
        };
        let [effect] = <[_; 1]>::try_from(effects).ok()?;
        Some((
            active_zones,
            crate::compiler_permanent_condition::wrap_static_effect(effect, Some(condition)),
            duration,
            syntax,
            mechanic,
        ))
    };
    let (active_zones, active, duration, syntax, mechanic) = scoped(then, guard.clone())?;
    let (_, inactive, _, _, _) = scoped(otherwise, EffectCondition::Not(Box::new(guard)))?;
    Some((
        AbilityAst::StaticEffects {
            active_zones,
            effects: vec![active, inactive],
            duration,
        },
        syntax,
        mechanic,
    ))
}

fn constant(expression: &Expr) -> Option<vizier_content_magic::CharacteristicExpression> {
    let Constant(value) = expression else {
        return None;
    };
    Some(vizier_content_magic::CharacteristicExpression::Constant(
        *value,
    ))
}

pub(in crate::compiler) fn paired_forest_count(
    first: &Ability,
    second: Option<&Ability>,
    clause: Option<&str>,
) -> Option<Lowered> {
    let Ability::Conditional {
        condition:
            Condition::ObjectMatches {
                object: Source,
                filter: Filter::Not(excluded),
            },
        then: idle,
        otherwise,
    } = first
    else {
        return None;
    };
    let Ability::Conditional {
        condition:
            Condition::ObjectMatches {
                object: Source,
                filter: Filter::Attacking,
            },
        then: attacking,
        otherwise: attacking_otherwise,
    } = second?
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), Filter::Attacking)
        || !otherwise.is_empty()
        || !attacking_otherwise.is_empty()
        || !clause?.contains(". As long as ")
    {
        return None;
    }
    let (idle_power, idle_toughness) = source_stats(idle)?;
    let (attack_power, attack_toughness) = source_stats(attacking)?;
    let controller = |player: &PlayerRef| matches!(player, PlayerRef::AbilityController);
    let defender = |player: &PlayerRef| matches!(player, PlayerRef::DefendingPlayerOf(object) if matches!(object.as_ref(), Source));
    (forest_count(idle_power, controller)
        && forest_count(idle_toughness, controller)
        && forest_count(attack_power, defender)
        && forest_count(attack_toughness, defender))
    .then(crate::characteristic_count::attacking_forest_count)
}

fn forest_count(expression: &Expr, who: impl Fn(&PlayerRef) -> bool) -> bool {
    let Some(terms) = battlefield_count(expression) else {
        return false;
    };
    matches!(terms,
        [Filter::Subtype(SubType::Forest), Filter::ControlledBy(PlayerSet::One(player))]
            | [Filter::ControlledBy(PlayerSet::One(player)), Filter::Subtype(SubType::Forest)] if who(player))
}

fn source_stats(abilities: &[Ability]) -> Option<(&Expr, &Expr)> {
    let [Change::SetBasePowerToughness { power, toughness }] =
        static_changes(abilities, |object| matches!(object, Source))?
    else {
        return None;
    };
    Some((power.as_ref()?, toughness.as_ref()?))
}

fn snow_lands(
    condition: &Condition,
    then: &[Ability],
    otherwise: &[Ability],
    host: aura::Host,
) -> Option<Lowered> {
    let Condition::ObjectMatches {
        object,
        filter: Filter::Attacking,
    } = condition
    else {
        return None;
    };
    (host.creature()
        && attached(object)
        && snow_modification(
            then,
            |player| matches!(player, PlayerRef::DefendingPlayerOf(object) if attached(object)),
        )
        && snow_modification(
            otherwise,
            |player| matches!(player, PlayerRef::ControllerOf(object) if attached(object)),
        ))
    .then(crate::compiler_static::snowblind::snow_land_modifier)
}

fn snow_modification(abilities: &[Ability], who: impl Fn(&PlayerRef) -> bool) -> bool {
    let Some([Change::Pump { power, toughness }]) = static_changes(abilities, attached) else {
        return false;
    };
    let (Some(power), Some(Expr::Minimum(count, bound))) = (negative(power), negative(toughness))
    else {
        return false;
    };
    let valid =
        |expression| {
            let Some(terms) = battlefield_count(expression) else {
                return false;
            };
            terms.len() == 3 && snow_land_terms(terms) && terms.iter().any(|term|
            matches!(term, Filter::ControlledBy(PlayerSet::One(player)) if who(player)))
        };
    valid(power)
        && valid(count)
        && matches!(bound.as_ref(), Expr::Subtract(value, one)
        if matches!(one.as_ref(), Constant(1)) && matches!(value.as_ref(), Expr::ObjectProperty {
            object, property: ir::Property::Toughness, information: ir::Information::CurrentOrLastKnown,
        } if attached(object)))
}

fn negative(value: &Expr) -> Option<&Expr> {
    let Expr::Multiply(left, right) = value else {
        return None;
    };
    match (left.as_ref(), right.as_ref()) {
        (Constant(-1), expression) | (expression, Constant(-1)) => Some(expression),
        _ => None,
    }
}

fn snow_land_terms(terms: &[Filter]) -> bool {
    terms
        .iter()
        .any(|term| matches!(term, Filter::CardType(CardType::Land)))
        && terms
            .iter()
            .any(|term| matches!(term, Filter::Supertype(SuperType::Snow)))
}

fn battlefield_count(expression: &Expr) -> Option<&[Filter]> {
    let Expr::CountObjects(objects) = expression else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(terms),
    } = objects.as_ref()
    else {
        return None;
    };
    Some(terms)
}

fn attached(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), Source))
}

fn static_changes(
    abilities: &[Ability],
    subject: impl FnOnce(&ObjectRef) -> bool,
) -> Option<&[Change]> {
    let [
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(object)),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    subject(object).then_some(changes)
}
