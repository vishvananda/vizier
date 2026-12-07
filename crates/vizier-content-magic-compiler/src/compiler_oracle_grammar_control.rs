//! Resolve source-dependent control and its target announcement as one contract.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationObject, DurationPlayer,
    MAXIMUM_DURATION_CONDITIONS,
};

use crate::compiler_clause_parts::creature_characteristics;
use crate::{
    ActivationSpec, TargetSpecCharacteristic, TargetSpecCharacteristicComparison,
    TargetSpecComparison, TargetSpecControllerRelation, TargetSpecPredicate,
};

use super::{
    Lowered, aura, first_target, mechanics, single_operation, single_target, target_domain,
    target_move, tokens, unannounced,
};

pub(super) fn unique_life_leader(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Condition, Expr, ObjectRef, PlayerNumber::Life, PlayerRef, PlayerSet};
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let Condition::ExistsPlayer {
        players: PlayerSet::All,
        binding,
        condition,
    } = condition
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::PlayerNumber {
                player: PlayerRef::Bound(left),
                number: Life,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value,
            },
    } = condition.as_ref()
    else {
        return None;
    };
    if left.0 != binding.0
        || !matches!(value, Expr::AmongPlayers {
        players: PlayerSet::OthersThan(PlayerRef::Bound(right)),
        number: Life,
        aggregation: ir::Aggregation::Maximum,
    } if right.0 == binding.0)
    {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    matches!(changes.as_slice(), [ir::Change::SetController(PlayerRef::Extreme {
        players,
        number: Life,
        highest: true,
    })] if matches!(players.as_ref(), PlayerSet::All))
    .then(crate::player_life::upkeep_unique_life_leader)
}

pub(super) fn activated(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let duration = target_control(operation)?;
    if matches!(
        duration,
        ir::Duration::WhileMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        }
    ) && opponent_chosen_creature(announcement)
    {
        return Some(crate::compiler_control::opponent_chosen_while_tapped(
            activation,
        ));
    }
    let target = single_target(announcement)?;
    if !battlefield_permanent(target) {
        return None;
    }
    let predicate = control_predicate(&target.filter)?;
    if matches!(
        duration,
        ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
    ) {
        return Some(crate::compiler_control::while_source(activation, predicate));
    }
    let conditions = match duration {
        ir::Duration::Either(parts) if (2..=MAXIMUM_DURATION_CONDITIONS).contains(&parts.len()) => {
            // The Oracle IR ends this duration at the first expired part.
            parts
                .iter()
                .map(while_condition)
                .collect::<Option<Vec<_>>>()?
        }
        duration => vec![while_condition(duration)?],
    };
    // A duration comparison reads live objects. A separate condition must
    // end the effect when the source leaves to avoid requiring its last-known power.
    if conditions
        .iter()
        .any(|condition| matches!(condition, DurationCondition::CompareCharacteristics { .. }))
        && !conditions.iter().any(|condition| {
            matches!(
                condition,
                DurationCondition::ObjectIsTapped {
                    object: DurationObject::Source
                } | DurationCondition::ObjectControlledBy {
                    object: DurationObject::Source,
                    ..
                }
            )
        })
    {
        return None;
    }
    crate::compiler_control::while_conditions(activation, predicate, conditions)
}

pub(super) fn unless_opponent_pays(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (payer, cost_to_pay, crate::ResolutionPaymentOutcome::Declined, branch) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !matches!(payer, ir::PlayerRef::FirstWilling(players) if opponents(players))
        || !battlefield_permanent(target)
        || !matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Artifact)
        )
        || !matches!(
            target_control(super::single_operation(branch)?)?,
            ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
        )
    {
        return None;
    }
    Some(crate::compiler_control::unless_opponent_pays(
        super::activation::fixed_activation(cost, limits)?,
        mechanics::fixed_mana(cost_to_pay)?,
    ))
}

fn target_control(operation: &ir::Operation) -> Option<&ir::Duration> {
    let (objects, duration) = control_effect(operation)?;
    first_target(objects).then_some(duration)
}

fn control_effect(operation: &ir::Operation) -> Option<(&ir::ObjectSet, &ir::Duration)> {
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
    matches!(
        changes.as_slice(),
        [ir::Change::SetController(ir::PlayerRef::AbilityController)]
    )
    .then_some((objects, duration))
}

pub(super) fn activated_composition(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if temporary_control_haste(&body.instructions).is_some() {
        let target = single_target(announcement)?;
        let opponent_creature = matches!(
            &target.filter,
            ir::ObjectFilter::AllOf(filters)
                if matches!(filters.as_slice(),
                    [ir::ObjectFilter::CardType(CardType::Creature),
                     ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))]
                    | [ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
                       ir::ObjectFilter::CardType(CardType::Creature)])
        );
        if !super::creature_permanent(target) && !opponent_creature {
            return None;
        }
        let predicate = super::spell_program::creature_filter(target)?;
        let (mut spell, _, mechanic) =
            crate::compiler_temporary_control::untap_haste_spell(Vec::new());
        let crate::AbilityAst::SpellEffects(ref mut effects) = spell else {
            return None;
        };
        effects.targets.first_mut()?.predicate = predicate;
        return Some((
            crate::compiler_activated::loyalty::activate_spell(
                super::activation::fixed_activation(cost, limits)?,
                spell,
            )?,
            "activated.temporary_control_untap_haste",
            mechanic,
        ));
    }
    if let Some((kind, keyword)) = untap_and_borrow(announcement, body) {
        return Some(crate::compiler_control::untap_and_borrow_activation(
            super::activation::fixed_activation(cost, limits)?,
            kind,
            keyword,
        ));
    }
    let [
        ir::Instruction::Effect { operation, .. },
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateDelayedTrigger {
                    event,
                    start: ir::DelayedStart::Immediately,
                    expires: None,
                    intervening_if: None,
                    body: delayed,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !source_controlled(target_control(operation)?) || !source_release_event(event) {
        return None;
    }
    let ir::Operation::Destroy {
        objects,
        regeneration: false,
    } = single_operation(delayed)?
    else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    let target = single_target(announcement)?;
    if !battlefield_permanent(target) {
        return None;
    }
    let predicate = control_predicate(&target.filter)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_control::source_release(
        activation,
        additional.into_iter().collect(),
        predicate,
    ))
}

fn source_release_event(event: &ir::EventSpec) -> bool {
    use ir::{
        EventSpec::Object,
        ObjectEvent::{BecomesUntapped, LeavesBattlefield},
        ObjectFilter::SameObject,
        ObjectRef::Source,
    };
    let ir::EventSpec::AnyOf(events) = event else {
        return false;
    };
    matches!(
        events.as_slice(),
        [
            Object {
                event: BecomesUntapped,
                objects: SameObject(Source)
            },
            Object {
                event: LeavesBattlefield,
                objects: SameObject(Source)
            }
        ] | [
            Object {
                event: LeavesBattlefield,
                objects: SameObject(Source)
            },
            Object {
                event: BecomesUntapped,
                objects: SameObject(Source)
            }
        ]
    )
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    if let Some(lowered) = gain_target_control(announcement, body) {
        return Some(lowered);
    }
    let (kind, keyword) = untap_and_borrow(announcement, body)?;
    Some(crate::compiler_control::untap_and_borrow_spell(
        kind, keyword,
    ))
}

pub(super) fn temporary_control_haste(steps: &[ir::Instruction]) -> Option<()> {
    use ir::{
        Change, Duration::EndOfTurn, EffectEvaluation::Snapshot, EffectSubjects,
        Instruction::Effect, Keyword, ObjectRef::Source, Operation,
    };
    let [
        Effect {
            operation: control, ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: Source,
                    affected: EffectSubjects::Objects(granted_to),
                    changes,
                    duration: EndOfTurn,
                    evaluation: Snapshot,
                },
            ..
        },
    ] = steps
    else {
        return None;
    };
    (matches!(target_control(control)?, EndOfTurn)
        && first_target(objects)
        && first_target(granted_to)
        && matches!(changes.as_slice(), [Change::GrantKeyword(Keyword::Haste)]))
    .then_some(())
}

pub(super) fn gain_target_control(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !battlefield_permanent(target) {
        return None;
    }
    let duration = match target_control(single_operation(body)?)? {
        ir::Duration::Indefinite => crate::EffectDuration::Permanent,
        ir::Duration::EndOfTurn => crate::EffectDuration::UntilEndOfTurn,
        _ => return None,
    };
    let predicate = match &target.filter {
        ir::ObjectFilter::Any => TargetSpecPredicate::Permanent,
        filter => TargetSpecPredicate::PermanentTypes(vec![target_move::type_filter(filter)?]),
    };
    Some((
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(predicate)],
            vec![crate::EffectSpec::SetController {
                recipient: crate::EffectRecipient::Target,
                controller: crate::EffectPlayer::AbilityController,
            }],
            Some(duration),
        ),
        "spell.gain_control",
        "continuous.gain_control",
    ))
}

fn untap_and_borrow(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(crate::PermanentType, crate::GrantedKeyword)> {
    use ir::{
        Duration::EndOfTurn, EffectEvaluation::Snapshot, EffectSubjects, Instruction::Effect,
        ObjectFilter as Filter, ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet::One,
    };

    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation: control, ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(granted_to),
                    changes,
                    duration: EndOfTurn,
                    evaluation: Snapshot,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateTrigger {
                    event,
                    duration: ir::Duration::Indefinite,
                    announcement: trigger_announcement,
                    body: delayed,
                    once: true,
                    intervening_if: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };

    if !first_target(objects)
        || !first_target(granted_to)
        || !matches!(target_control(control)?, EndOfTurn)
        || !unannounced(trigger_announcement)
        || !matches!(
            event.as_ref(),
            ir::EventSpec::Player {
                event: ir::PlayerEvent::LosesControl,
                players: One(AbilityController),
                objects: Some(Filter::SameObject(ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                })),
            }
        )
        || !matches!(
            single_operation(delayed)?,
            Operation::SetTapped {
                objects: ObjectSet::One(ObjectRef::EventSubject),
                tapped: true
            }
        )
    {
        return None;
    }
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    let target = single_target(announcement)?;
    if !battlefield_permanent(target) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let relation =
        |filter: &Filter| matches!(filter, Filter::ControlledBy(players) if opponents(players));
    let kind = match filters.as_slice() {
        [Filter::CardType(kind), filter] | [filter, Filter::CardType(kind)] if relation(filter) => {
            kind
        }
        _ => return None,
    };
    Some((
        target_move::permanent_type(kind)?,
        super::super::keywords::granted_flag(keyword)?,
    ))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, ObjectSet};

    if !unannounced(announcement) {
        return optional_unblocked_control(event, announcement, body);
    }
    let (objects, duration) = control_effect(single_operation(body)?)?;
    match (event, objects) {
        (
            ir::EventSpec::Turn {
                players: ir::PlayerSet::All,
                point: ir::TurnPoint::CombatEnds,
            },
            ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: Filter::AllOf(filters),
            },
        ) if source_controlled(duration)
            && matches!(
                filters.as_slice(),
                [
                    Filter::CardType(CardType::Creature),
                    Filter::BlockingObject(ObjectRef::Source)
                ] | [
                    Filter::BlockingObject(ObjectRef::Source),
                    Filter::CardType(CardType::Creature)
                ]
            ) =>
        {
            Some(crate::compiler_triggers::combat_control::end_combat_blocker_control())
        }
        (
            ir::EventSpec::Damage(event),
            ObjectSet::One(ObjectRef::Damage(ir::DamageSubject::Recipient)),
        ) if aura_host.is_some_and(aura::Host::creature)
            && matches!(
                duration,
                ir::Duration::WhileOnBattlefield(ObjectRef::Source)
            )
            && matches!(event,
                ir::DamageEvent {
                    sources: Filter::SameObject(ObjectRef::AttachedTo(source)),
                    source_kind: ir::ObjectKind::Permanent,
                    recipients: ir::DamageRecipients::Objects(Filter::CardType(CardType::Creature)),
                    grouping: ir::DamageGrouping::SourceRecipient,
                    kind: ir::DamageKind::Any,
                    subject: ir::DamageSubject::Source,
                } if matches!(source.as_ref(), ObjectRef::Source)) =>
        {
            Some(crate::compiler_triggers::attached_damage_control::attached_damage_control())
        }
        _ => None,
    }
}

fn optional_unblocked_control(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        ObjectFilter as Filter, ObjectRef::Source, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    if !matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::AttacksAndIsNotBlocked,
            objects: Filter::SameObject(Source),
        }
    ) {
        return None;
    }
    let target = single_target(announcement)?;
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !battlefield_permanent(target)
        || !matches!(filters.as_slice(),
        [Filter::CardType(CardType::Land), Filter::ControlledBy(One(ir::PlayerRef::DefendingPlayerOf(source)))]
            if matches!(source.as_ref(), Source))
    {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, branch) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: AbilityController,
            body: gain,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let duration = target_control(single_operation(gain)?)?;
    if !source_controlled(duration)
        || !matches!(single_operation(branch)?, Operation::CreateContinuousEffect {
            source: Source,
            affected: ir::EffectSubjects::Objects(ObjectSet::One(Source)),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } if matches!(changes.as_slice(),
            [ir::Change::Rule(ir::RuleChange::CombatDamage(ir::CombatDamageRule::NoAssignment))]))
    {
        return None;
    }
    Some(crate::compiler_control::unblocked_gain_control(
        while_condition(duration)?,
    ))
}

fn source_controlled(duration: &ir::Duration) -> bool {
    matches!(
        duration,
        ir::Duration::WhileControlled {
            object: ir::ObjectRef::Source,
            player: ir::PlayerRef::AbilityController,
        }
    )
}

fn battlefield_permanent(target: &ir::TargetSpec) -> bool {
    target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    )
}

fn control_predicate(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{CardType as Type, Subtype};
    match filter {
        Type(kind @ (CardType::Artifact | CardType::Creature)) => {
            Some(TargetSpecPredicate::PermanentTypes(vec![
                target_move::permanent_type(kind)?,
            ]))
        }
        Subtype(kind) => Some(TargetSpecPredicate::PermanentSubtypes(vec![
            tokens::creature_subtype(kind)?.to_owned(),
        ])),
        _ => {
            let refinement = creature_refinement(filter)?;
            if let Some(land) = controller_land(refinement) {
                return Some(creature_characteristics(
                    Vec::new(),
                    TargetSpecControllerRelation::ControllerControlsBasicLand(land),
                ));
            }
            if !power_at_most_source_power(refinement) {
                return None;
            }
            let mut predicate =
                creature_characteristics(Vec::new(), TargetSpecControllerRelation::Any);
            if let TargetSpecPredicate::PermanentCharacteristics { comparisons, .. } =
                &mut predicate
            {
                comparisons.push(TargetSpecCharacteristicComparison {
                    target: TargetSpecCharacteristic::Power,
                    comparison: TargetSpecComparison::LessThanOrEqual,
                    source: TargetSpecCharacteristic::Power,
                });
            }
            Some(predicate)
        }
    }
}

fn creature_refinement(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
    use ir::ObjectFilter::{AllOf, CardType as Type};
    let AllOf(parts) = filter else { return None };
    match parts.as_slice() {
        [Type(CardType::Creature), refinement] | [refinement, Type(CardType::Creature)] => {
            Some(refinement)
        }
        _ => None,
    }
}

fn controller_land(filter: &ir::ObjectFilter) -> Option<crate::BasicLandType> {
    let ir::ObjectFilter::ControlledBy(ir::PlayerSet::Matching { binding, condition }) = filter
    else {
        return None;
    };
    let Some((ir::PlayerRef::Bound(controller), ir::ObjectFilter::Subtype(subtype), 1)) =
        control_count(condition.as_ref())
    else {
        return None;
    };
    if binding.0 != controller.0 {
        return None;
    }
    crate::compiler_clause_parts::basic_land_subtype(mechanics::land_label(subtype)?)
}

fn power_at_most_source_power(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Source,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown,
                },
            },
        }
    )
}

fn while_condition(duration: &ir::Duration) -> Option<DurationCondition> {
    use ir::{Duration, ObjectRef, PlayerRef};
    Some(match duration {
        Duration::WhileControlled {
            player: PlayerRef::AbilityController,
            object: ObjectRef::Source,
        } => DurationCondition::ObjectControlledBy {
            object: DurationObject::Source,
            player: DurationPlayer::EffectController,
        },
        Duration::WhileMatches {
            object: ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        } => DurationCondition::ObjectIsTapped {
            object: DurationObject::Source,
        },
        Duration::WhileMatches {
            object:
                ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
            filter,
        } if power_at_most_source_power(filter) => DurationCondition::CompareCharacteristics {
            left_object: DurationObject::Affected,
            left: DurationCharacteristic::Power,
            comparison: DurationComparison::LessThanOrEqual,
            right_object: DurationObject::Source,
            right: DurationCharacteristic::Power,
        },
        _ => return None,
    })
}

fn opponent_chosen_creature(announcement: &ir::Announcement) -> bool {
    let [target] = announcement.targets.as_slice() else {
        return false;
    };
    announcement.modes.is_none()
        && target.slot.0 == 0
        && target.players.is_none()
        && target.distribute.is_none()
        && target.constraints.is_empty()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && battlefield_permanent(target)
        && matches!(&target.chooser, Some(ir::PlayerRef::OneOf(players)) if opponents(players))
        // In the grammar's opponent-choice-controlled production this is the same chooser.
        && matches!(creature_refinement(&target.filter),
            Some(ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::OneOf(players))))
            if opponents(players))
}

fn opponents(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
}
