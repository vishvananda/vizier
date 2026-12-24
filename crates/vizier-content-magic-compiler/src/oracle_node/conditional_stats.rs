//! Continuous contributions whose guard and operands share a source
//! or attachment. The engine checks the live host on every evaluation.
use super::{NodeStatic, context::Host, static_ability};
use crate::{PermanentType, compiler_effects, compiler_static};
use oracle_ir_grammar::model::{
    ir::{
        self, Ability, Change, Comparison, Condition, Expr, Expr::Constant, ObjectFilter as Filter,
        ObjectRef, ObjectRef::Source, PlayerRef, PlayerSet, RuleChange,
    },
    mtg_types::{CardType, SuperType},
};
use vizier_rules::{ContributionKind, RestrictionKind};

pub(super) fn lower(
    condition: &Condition,
    then: &[Ability],
    otherwise: &[Ability],
    host: Option<Host>,
) -> Option<NodeStatic> {
    if !otherwise.is_empty() {
        return (host == Some(Host::Typed(PermanentType::Creature))
            && snow_lands(condition, then, otherwise))
        .then(|| {
            static_ability::selected_contribution(
                compiler_static::attached_selector(PermanentType::Creature),
                compiler_effects::constant_contribution_program(
                    Vec::new(),
                    ContributionKind::ModifyAttachedPowerToughnessSnowLands,
                ),
                Vec::new(),
                false,
            )
        });
    }
    if let Condition::Not(guard) = condition
        && combat_history(guard)
    {
        let [
            Change::Rule(RuleChange::Prohibit(ir::ObjectAction::BeTargeted(Filter::OnStack(
                ir::StackTrait::Spell,
            )))),
        ] = static_changes(then, |object| matches!(object, Source))?
        else {
            return None;
        };
        Some(static_ability::source_contribution(
            compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::CantBeTargetedBySpellsUnlessAttackedOrBlocked,
            ),
            Vec::new(),
            false,
        ))
    } else if let Condition::ObjectMatches {
        object,
        filter: Filter::Not(excluded),
    } = condition
        && host == Some(Host::Typed(PermanentType::Artifact))
        && attached(object)
        && matches!(excluded.as_ref(), Filter::CardType(CardType::Creature))
        && artifact_animation(static_changes(then, attached)?)
    {
        Some(static_ability::selected_contribution(
            compiler_static::attached_selector(PermanentType::Artifact),
            compiler_static::static_animate_noncreature_artifact_mana_value_program(false),
            Vec::new(),
            false,
        ))
    } else {
        None
    }
}

/// Both stats use this host's mana value. Adding types preserves its
/// existing types (205.1b). This operation does not remove abilities.
pub(crate) fn artifact_animation(changes: &[Change]) -> bool {
    animation(changes, attached)
}

pub(crate) fn lingering(objects: &ir::ObjectSet, changes: &[Change]) -> bool {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    let [Change::RemoveAllAbilities, rest @ ..] = changes else {
        return false;
    };
    matches!(filters.as_slice(),
        [Filter::CardType(CardType::Artifact), Filter::Not(excluded)]
        | [Filter::Not(excluded), Filter::CardType(CardType::Artifact)]
            if matches!(excluded.as_ref(), Filter::CardType(CardType::Creature)))
        && animation(rest, |object| matches!(object, ObjectRef::Affected))
}

fn animation(changes: &[Change], same_object: fn(&ObjectRef) -> bool) -> bool {
    let [
        Change::AddCardType(first),
        Change::AddCardType(second),
        Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        },
    ] = changes
    else {
        return false;
    };
    matches!(
        (first, second),
        (CardType::Artifact, CardType::Creature) | (CardType::Creature, CardType::Artifact)
    ) && mana_value(power, same_object)
        && mana_value(toughness, same_object)
}

fn mana_value(value: &ir::Expr, same_object: fn(&ObjectRef) -> bool) -> bool {
    matches!(value, ir::Expr::ObjectProperty {
        object,
        property: ir::Property::ManaValue,
        information: ir::Information::CurrentOrLastKnown,
    } if same_object(object))
}

pub(crate) fn combat_history(condition: &Condition) -> bool {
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

pub(crate) fn snow_lands(condition: &Condition, then: &[Ability], otherwise: &[Ability]) -> bool {
    let Condition::ObjectMatches {
        object,
        filter: Filter::Attacking,
    } = condition
    else {
        return false;
    };
    attached(object)
        && snow_modification(
            then,
            |player| matches!(player, PlayerRef::DefendingPlayerOf(object) if attached(object)),
        )
        && snow_modification(
            otherwise,
            |player| matches!(player, PlayerRef::ControllerOf(object) if attached(object)),
        )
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

pub(crate) fn snow_land_terms(terms: &[Filter]) -> bool {
    terms
        .iter()
        .any(|term| matches!(term, Filter::CardType(CardType::Land)))
        && terms
            .iter()
            .any(|term| matches!(term, Filter::Supertype(SuperType::Snow)))
}

pub(crate) fn battlefield_count(expression: &Expr) -> Option<&[Filter]> {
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

pub(crate) fn static_changes(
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

/// The two independent guards of a source-relative combat definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CombatRole {
    Attacking,
    NotAttacking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForestOwner {
    Controller,
    Defender,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ForestDefinition {
    pub role: CombatRole,
    pub power: ForestOwner,
    pub toughness: ForestOwner,
}

pub(super) fn combat_role(condition: &ir::Condition) -> Option<CombatRole> {
    let Condition::ObjectMatches {
        object: Source,
        filter,
    } = condition
    else {
        return None;
    };
    if matches!(filter, Filter::Attacking) {
        return Some(CombatRole::Attacking);
    }
    if matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Attacking)) {
        return Some(CombatRole::NotAttacking);
    }
    None
}

/// Lower each count independently, consuming the complete predicate.
pub(super) fn forest_count(expression: &Expr) -> Option<ForestOwner> {
    let terms = battlefield_count(expression)?;
    if terms.len() != 2
        || !terms.iter().any(|term| {
            matches!(
                term,
                Filter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Forest)
            )
        })
    {
        return None;
    }
    let owner = terms.iter().find_map(|term| {
        if let Filter::ControlledBy(PlayerSet::One(player)) = term {
            if matches!(player, PlayerRef::AbilityController) { return Some(ForestOwner::Controller); }
            if matches!(player, PlayerRef::DefendingPlayerOf(object) if matches!(object.as_ref(), Source)) { return Some(ForestOwner::Defender); }
        }
        None
    })?;
    Some(owner)
}

/// Bind exactly one branch for each role, with both independent stat counts.
pub(crate) fn forest_pair(facts: &[(usize, ForestDefinition)]) -> Option<(usize, usize)> {
    let [(first, a), (second, b)] = facts else {
        return None;
    };
    let valid = |fact: &ForestDefinition| match fact.role {
        CombatRole::Attacking => {
            fact.power == ForestOwner::Defender && fact.toughness == ForestOwner::Defender
        }
        CombatRole::NotAttacking => {
            fact.power == ForestOwner::Controller && fact.toughness == ForestOwner::Controller
        }
    };
    (valid(a) && valid(b) && a.role != b.role).then_some((*first, *second))
}

pub(super) fn combat_characteristic(
    lowering: &mut super::Lowering,
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
) -> Option<super::static_ability::NodeStatic> {
    if let Some(role) = lowering.forest_guard
        && matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && let [
            ir::Change::SetBasePowerToughness {
                power: Some(power),
                toughness: Some(toughness),
            },
        ] = changes
        && let (Some(power), Some(toughness)) = (forest_count(power), forest_count(toughness))
    {
        lowering.forest_definition = Some(ForestDefinition {
            role,
            power,
            toughness,
        });
        let value = crate::CharacteristicExpression::Count(
            crate::CharacteristicCount::SourceControllerOrAttackingDefenderForests,
        );
        return Some(super::static_ability::NodeStatic {
            contribution: None,
            effects: Vec::new(),
            program: crate::characteristic_count::program(Some(&value), Some(&value)),
            zones: Some(vec![crate::AbilityZone::Any]),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        });
    }
    None
}
