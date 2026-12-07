//! Subjects and targets of fixed activations.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::ability_spec::one;
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, TargetSpecPredicate,
};

use super::{
    Lowered, attached_effects, aura, first_target, single_announced_target, single_target,
    spell_program, target_domain, target_move, unannounced,
};

pub(super) fn lower(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation};

    let target = single_announced_target(announcement)?;
    let (predicate, effect, syntax, mechanic) = match operation {
        Operation::Mill {
            players,
            amount: Constant(count),
        } if *count > 0 && spell_program::first_player(players) => (
            player_target(target)?,
            EffectSpec::Primitive(EffectPrimitive::Mill {
                count: NumberExpr::Constant(i64::from(u16::try_from(*count).ok()?)),
                recipient: EffectRecipient::Target,
            }),
            "activated.target_player_mill",
            "zone.mill_target_player",
        ),
        Operation::LoseLife {
            players,
            amount: Constant(amount),
        } if (0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount)
            && spell_program::first_player(players) =>
        {
            (
                player_target(target)?,
                EffectSpec::LoseLife {
                    amount: NumberExpr::Constant(*amount),
                    recipient: EffectRecipient::Target,
                },
                "activated.target_player_loses_life",
                "life.targeted_loss",
            )
        }
        Operation::Counter {
            objects,
            destination: ir::MovementDestination::OwnersGraveyard(arrival),
            destination_when: None,
        } if first_target(objects) && arrival.counters.is_empty() && arrival.states.is_empty() => {
            let (predicate, syntax, mechanic) = counter_target(target)?;
            (
                predicate,
                EffectSpec::CounterTarget(crate::EffectRecipient::Target),
                syntax,
                mechanic,
            )
        }
        _ => return None,
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: vec![one(predicate)],
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

/// Additional announced creature predicates for temporary activated effects.
pub(super) fn temporary_creature(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use crate::TargetSpecControllerRelation;
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SuperType;

    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let (controller, other, color, supertype) = match filters.as_slice() {
        [
            Filter::CardType(CardType::Creature),
            Filter::Supertype(SuperType::Legendary),
        ]
        | [
            Filter::Supertype(SuperType::Legendary),
            Filter::CardType(CardType::Creature),
        ] => (
            TargetSpecControllerRelation::Any,
            false,
            None,
            Some("Legendary"),
        ),
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::Not(excluded),
        ] if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)) => (
            TargetSpecControllerRelation::SourceController,
            true,
            None,
            None,
        ),
        [
            Filter::CardType(CardType::Creature),
            Filter::Color(color),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::Not(excluded),
        ]
        | [
            Filter::Color(color),
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::Not(excluded),
        ] if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)) => (
            TargetSpecControllerRelation::SourceController,
            true,
            Some(super::color(color)?),
            None,
        ),
        _ => return None,
    };
    let mut predicate =
        crate::compiler_clause_parts::creature_characteristics(Vec::new(), controller);
    let TargetSpecPredicate::PermanentCharacteristics {
        required_supertypes,
        required_colors,
        exclude_source,
        ..
    } = &mut predicate
    else {
        return None;
    };
    required_supertypes.extend(supertype.map(str::to_owned));
    required_colors.extend(color);
    *exclude_source = other;
    Some(predicate)
}

pub(super) fn player_target(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ir::ObjectFilter::Any)
    {
        return None;
    }
    match target.players.as_ref()? {
        ir::PlayerSet::All => Some(TargetSpecPredicate::Player),
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => {
            Some(TargetSpecPredicate::OpponentPlayer)
        }
        _ => None,
    }
}

fn counter_target(
    target: &ir::TargetSpec,
) -> Option<(TargetSpecPredicate, &'static str, &'static str)> {
    use ir::{ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Recipients};

    if target.players.is_some() {
        return None;
    }
    if target_domain(target, &ObjectKind::Ability, ir::EventZone::Stack) {
        let Filter::AllOf(filters) = &target.filter else {
            return None;
        };
        let ([
            Filter::OnStack(ir::StackTrait::Activated),
            Filter::AbilityOf(source),
        ]
        | [
            Filter::AbilityOf(source),
            Filter::OnStack(ir::StackTrait::Activated),
        ]) = filters.as_slice()
        else {
            return None;
        };
        return Some((
            TargetSpecPredicate::ActivatedAbilityFromSourceTypes(vec![target_move::type_filter(
                source,
            )?]),
            "activated.counter_target_activated_ability",
            "stack.counter_target_activated_ability",
        ));
    }
    if !target_domain(target, &ObjectKind::Spell, ir::EventZone::Stack) {
        return None;
    }
    let predicate = match &target.filter {
        Filter::TargetsAny(recipients)
            if matches!(
                recipients.as_ref(),
                Recipients::Objects(ObjectSet::One(ObjectRef::Source))
            ) =>
        {
            return Some((
                TargetSpecPredicate::SpellTargetingSource,
                "activated.counter_targeting_spell",
                "stack.counter_target",
            ));
        }
        Filter::Color(color) => TargetSpecPredicate::SpellColor(super::color(color)?),
        Filter::AllOf(filters) if instant_or_aura_targeting_own_permanent(filters) => {
            TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent {
                card_types: vec!["instant".to_owned()],
                aura: true,
            }
        }
        filter => spell_program::counter_filter(filter)?.0,
    };
    Some((
        predicate,
        "activated.counter_target_spell",
        "stack.counter_target",
    ))
}

pub(super) fn instant_or_aura_targeting_own_permanent(filters: &[ir::ObjectFilter]) -> bool {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet, Recipients};
    let ([Filter::AnyOf(types), Filter::TargetsAny(recipients)]
    | [Filter::TargetsAny(recipients), Filter::AnyOf(types)]) = filters
    else {
        return false;
    };
    matches!(
        types.as_slice(),
        [
            Filter::Subtype(SubType::Aura),
            Filter::CardType(CardType::Instant)
        ] | [
            Filter::CardType(CardType::Instant),
            Filter::Subtype(SubType::Aura)
        ]
    ) && matches!(
        recipients.as_ref(),
        Recipients::Objects(ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        })
    )
}

pub(super) fn source_is_selected(announcement: &ir::Announcement, objects: &ir::ObjectSet) -> bool {
    unannounced(announcement) && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
}

pub(super) fn source_unblockable(
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<EffectSpec> {
    use ir::{Change, ObjectAction, ObjectFilter, RuleChange};
    (source_is_selected(announcement, objects)
        && matches!(
            changes,
            [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(
                ObjectFilter::Any,
            )))]
        ))
    .then_some(EffectSpec::CantBeBlockedUntilEndOfTurn {
        recipient: EffectRecipient::Source,
    })
}

pub(super) fn attached_is_selected(
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    aura_host: Option<aura::Host>,
) -> bool {
    aura_host.is_some_and(aura::Host::creature)
        && unannounced(announcement)
        && matches!(objects, ir::ObjectSet::One(host)
            if attached_effects::resolution_host(host))
}

pub(super) fn typed_target(
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
) -> Option<TargetSpecPredicate> {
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
    if let Some(predicate) = spell_program::creature_filter(target) {
        return Some(predicate);
    }
    if let ir::ObjectFilter::AnyOf(filters) = &target.filter
        && filters.len() > 1
        && let Some(mut types) = filters
            .iter()
            .map(target_move::type_filter)
            .collect::<Option<Vec<_>>>()
    {
        types.sort_unstable();
        types.dedup();
        return Some(TargetSpecPredicate::PermanentTypes(types));
    }
    power_or_toughness_target(&target.filter)
        .or_else(|| target_move::destruction_filter(&target.filter))
}

fn power_or_toughness_target(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Property};
    let AllOf(filters) = filter else {
        return None;
    };
    let ([Type(CardType::Creature), Property { property, test }]
    | [Property { property, test }, Type(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::LessOrEqual,
        value: ir::Expr::Constant(maximum),
    } = test
    else {
        return None;
    };
    match property {
        ir::Property::Power => Some(TargetSpecPredicate::CreaturePowerAtMost(*maximum)),
        ir::Property::Toughness => Some(TargetSpecPredicate::CreatureToughnessAtMost {
            maximum: *maximum,
            controller: crate::TargetSpecControllerRelation::Any,
        }),
        _ => None,
    }
}

pub(super) fn controlled_creatures(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, ControlledBy};
    let controller = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    matches!(filter, AllOf(filters) if matches!(filters.as_slice(), [Type(CardType::Creature), ControlledBy(players)]
        | [ControlledBy(players), Type(CardType::Creature)] if controller(players)))
}
