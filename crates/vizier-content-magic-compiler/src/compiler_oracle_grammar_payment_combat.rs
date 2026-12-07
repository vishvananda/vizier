//! Combat payments tied to the source or to a captured attachment host.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, aura, creature_permanent, first_target, mechanics, payment, single_operation,
    single_target, unannounced,
};

use ir::{
    Change, EffectEvaluation, EventSpec, ObjectEvent, ObjectFilter as Filter,
    ObjectRef::{AttachedTo, EventSubject, Source},
    ObjectSet, Operation,
    PlayerRef::AbilityController,
};

pub(super) fn attacking_payment(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [
        ir::Instruction::ForEachObject {
            binding,
            objects,
            body,
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    if let [unpaid] = rest {
        return first_strike_for_unpaid_attackers(cost, limits, body, objects, binding, unpaid);
    }
    if !rest.is_empty() {
        return None;
    }
    let (
        ir::PlayerRef::ControllerOf(player_object),
        payment,
        crate::ResolutionPaymentOutcome::Declined,
        unpaid,
    ) = payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    if !matches!(player_object.as_ref(), ir::ObjectRef::Bound(player_binding) if player_binding.0 == binding.0)
    {
        return None;
    }
    let filters = battlefield_creatures(objects)?;
    let condition = filters.iter().find(|filter| {
        !matches!(
            filter,
            Filter::CardType(CardType::Creature) | Filter::Attacking
        )
    })?;
    filters
        .iter()
        .any(|filter| matches!(filter, Filter::Attacking))
        .then_some(())?;
    match condition {
        Filter::Not(keyword)
            if matches!(keyword.as_ref(), Filter::HasKeyword(ir::Keyword::Flying)) =>
        {
            attacker_blocker_first_strike(cost, limits, payment, unpaid, binding)
        }
        Filter::Color(color) => {
            attacker_color_prevention(cost, limits, payment, unpaid, binding, color)
        }
        _ => None,
    }
}

fn first_strike_for_unpaid_attackers(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    payments: &ir::Program,
    attackers: &ObjectSet,
    binding: &ir::LoopBinding,
    unpaid: &ir::Instruction,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: ir::PlayerRef::ControllerOf(attacker),
                    cost: payment,
                    optional: true,
                },
        },
    ] = payments.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(attacker.as_ref(), ir::ObjectRef::Bound(subject) if subject.0 == binding.0)
        || !battlefield_creatures(attackers)?.iter().any(|filter| matches!(filter, Filter::Attacking))
        || !battlefield_creatures(attackers)?.iter().any(|filter| {
            matches!(filter, Filter::Not(keyword) if matches!(keyword.as_ref(), Filter::HasKeyword(ir::Keyword::Flying)))
        }) {
        return None;
    }
    let ir::Instruction::Effect {
        operation:
            Operation::CreateContinuousEffect {
                source: Source,
                affected: ir::EffectSubjects::Objects(blockers),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: EffectEvaluation::Snapshot,
            },
        ..
    } = unpaid
    else {
        return None;
    };
    if !matches!(
        changes.as_slice(),
        [Change::GrantKeyword(ir::Keyword::FirstStrike)]
    ) {
        return None;
    }
    let filters = battlefield_creatures(blockers)?;
    if !filters.iter().any(|filter| {
        matches!(filter, Filter::ControlledBy(ir::PlayerSet::One(AbilityController)))
    }) || !filters.iter().any(|filter| {
        matches!(filter, Filter::BlockingAny(filter) if matches!(filter.as_ref(),
            Filter::InSet(set) if matches!(set.as_ref(), ObjectSet::Unpaid(unpaid) if unpaid.0 == result.0)))
    }) {
        return None;
    }
    lower_first_strike_payment(cost, limits, payment)
}

fn attacker_blocker_first_strike(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    payment: &ir::Cost,
    unpaid: &ir::Program,
    binding: &ir::LoopBinding,
) -> Option<Lowered> {
    let blockers = battlefield_creatures(first_strike(unpaid)?)?;
    if !blockers.iter().any(|filter| {
        matches!(filter, Filter::BlockingObject(ir::ObjectRef::Bound(host)) if host.0 == binding.0)
    }) || !blockers.iter().any(|filter| {
        matches!(filter, Filter::ControlledBy(ir::PlayerSet::One(AbilityController)))
    }) {
        return None;
    }
    lower_first_strike_payment(cost, limits, payment)
}

fn lower_first_strike_payment(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    payment: &ir::Cost,
) -> Option<Lowered> {
    let [ir::CostPart::Mana(symbols)] = payment.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
        return None;
    };
    let amount = i64::from(*amount);
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&amount) {
        return None;
    }
    Some(
        crate::compiler_activated::combat_payment::first_strike_payment(
            super::activation::fixed_activation(cost, limits)?,
            amount,
        ),
    )
}

fn attacker_color_prevention(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    payment: &ir::Cost,
    unpaid: &ir::Program,
    binding: &ir::LoopBinding,
    color: &ir::ManaColor,
) -> Option<Lowered> {
    let mana = mechanics::fixed_mana(payment)?;
    let [
        crate::ManaSymbol::Generic(generic),
        crate::ManaSymbol::Kind(kind),
    ] = mana.symbols.as_slice()
    else {
        return None;
    };
    if *generic == 0
        || *kind != super::player_rules::mana_kind(color)?
        || matches!(kind, crate::ManaKind::Colorless)
    {
        return None;
    }
    let Operation::CreateReplacement {
        event,
        body,
        duration: ir::Duration::EndOfTurn,
        limit: ir::ReplacementLimit::UntilExpired,
    } = single_operation(unpaid)?
    else {
        return None;
    };
    let ir::ReplacementEvent::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources: Filter::SameObject(ir::ObjectRef::Bound(source)),
        recipients: ir::DamageRecipients::Any,
        kind: ir::DamageKind::Combat,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    }) = event
    else {
        return None;
    };
    if source.0 != binding.0
        || !matches!(
            single_operation(body),
            Some(Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
            })
        )
    {
        return None;
    }
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(
        crate::compiler_attacking_prevention::colored_attacker_payment(
            activation,
            additional.into_iter().collect(),
            super::color(color)?,
            mana,
        ),
    )
}

fn battlefield_creatures(objects: &ObjectSet) -> Option<&[Filter]> {
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    (filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature))))
    .then_some(filters)
}

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if unannounced(announcement) {
        return block_first_strike(event, body)
            .or_else(|| combat_delayed_keyword(event, body))
            .or_else(|| unblocked_assignment_and_discard(event, body, aura_host?))
            .or_else(|| attached_payment(event, body, aura_host?));
    }
    unblocked_combat_damage(event, announcement, body, aura_host)
        .or_else(|| blocked_host_power_damage(event, announcement, body, aura_host?))
}

fn unblocked_combat_damage(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use crate::UnblockedDamageAmount::{Fixed, PowerPlus};

    let EventSpec::Object {
        event: ObjectEvent::AttacksAndIsNotBlocked,
        objects: Filter::SameObject(subject),
    } = event
    else {
        return None;
    };
    let target = single_target(announcement)?;
    match subject {
        Source if creature_permanent(target) => {
            let Fixed(amount) = accepted_combat_damage(body, &AbilityController, &Source)? else {
                return None;
            };
            Some(crate::compiler_combat_partition::source_unblocked_damage(
                amount,
            ))
        }
        AttachedTo(source)
            if matches!(source.as_ref(), Source)
                && aura_host.is_some_and(aura::Host::creature)
                && other_combat_creature(target) =>
        {
            let controller = ir::PlayerRef::ControllerOf(Box::new(EventSubject));
            let PowerPlus(amount) = accepted_combat_damage(body, &controller, &EventSubject)?
            else {
                return None;
            };
            (amount > 0)
                .then(|| crate::compiler_combat_partition::attached_unblocked_damage(amount))
        }
        _ => None,
    }
}

fn other_combat_creature(target: &ir::TargetSpec) -> bool {
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return false;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return false;
    };
    let ([Filter::CardType(CardType::Creature), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return false;
    };
    matches!(excluded.as_ref(), Filter::SameObject(EventSubject))
}

fn accepted_combat_damage(
    body: &ir::Program,
    chooser: &ir::PlayerRef,
    subject: &ir::ObjectRef,
) -> Option<crate::UnblockedDamageAmount> {
    use ir::Expr;
    let (player, cost, crate::ResolutionPaymentOutcome::Paid, paid) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: cost_actor,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let is_chooser = |player: &ir::PlayerRef| match (player, chooser) {
        (AbilityController, AbilityController) => true,
        (ir::PlayerRef::ControllerOf(player), ir::PlayerRef::ControllerOf(chooser)) => {
            matches!(
                (player.as_ref(), chooser.as_ref()),
                (EventSubject, EventSubject)
            )
        }
        _ => false,
    };
    if !is_chooser(player) || !is_chooser(cost_actor) {
        return None;
    }
    let Operation::DealDamage {
        source,
        recipients: ir::Recipients::Objects(targets),
        amount,
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(body)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let is_subject = |object: &ir::ObjectRef| {
        matches!(
            (object, subject),
            (Source, Source) | (EventSubject, EventSubject)
        )
    };
    if !is_subject(source) || !first_target(targets) {
        return None;
    }
    no_combat_assignment(paid, is_subject)?;
    let is_power = |amount: &Expr| {
        matches!(amount, Expr::ObjectProperty {
        object, property: ir::Property::Power, information: ir::Information::CurrentOrLastKnown,
    } if is_subject(object))
    };
    match amount {
        Expr::Constant(value) if *value > 0 => Some(crate::UnblockedDamageAmount::Fixed(*value)),
        value if is_power(value) => Some(crate::UnblockedDamageAmount::PowerPlus(0)),
        Expr::Add(power, offset) if is_power(power) => {
            let Expr::Constant(value) = offset.as_ref() else {
                return None;
            };
            (*value > 0).then_some(crate::UnblockedDamageAmount::PowerPlus(*value))
        }
        _ => None,
    }
}

pub(super) fn spell(operation: &Operation) -> Option<Lowered> {
    let Operation::CreateTrigger {
        event,
        announcement,
        body,
        duration: ir::Duration::EndOfTurn,
        once: false,
        intervening_if: None,
    } = operation
    else {
        return None;
    };
    let EventSpec::Object {
        event: ObjectEvent::AttacksAndIsNotBlocked,
        objects,
    } = event.as_ref()
    else {
        return None;
    };
    (super::activation::controlled_creatures(objects)
        && creature_permanent(single_target(announcement)?)
        && accepted_combat_damage(body, &AbilityController, &EventSubject)?
            == crate::UnblockedDamageAmount::PowerPlus(0))
    .then(crate::compiler_combat_partition::delayed_unblocked_power_damage)
}

fn unblocked_assignment_and_discard(
    event: &EventSpec,
    body: &ir::Program,
    host: aura::Host,
) -> Option<Lowered> {
    if !host.creature()
        || !matches!(event, EventSpec::Object {
        event: ObjectEvent::AttacksAndIsNotBlocked,
        objects: Filter::SameObject(AttachedTo(source)),
    } if matches!(source.as_ref(), Source))
    {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, paid) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let Operation::Discard {
        players: ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(attacker)),
        amount: ir::Expr::Constant(1),
        random: true,
    } = single_operation(paid)?
    else {
        return None;
    };
    matches!(attacker.as_ref(), EventSubject).then_some(())?;
    no_combat_assignment(body, |object| matches!(object, EventSubject))?;
    Some(crate::compiler_triggers::attached_object::unblocked_assignment_and_discard())
}

fn combat_delayed_keyword(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            point: ir::TurnPoint::CombatBegins,
            players: ir::PlayerSet::All
        }
    ) {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Declined, branch) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let Operation::CreateTrigger {
        event,
        announcement,
        body,
        duration: ir::Duration::EndOfCombat,
        once: false,
        intervening_if: None,
    } = single_operation(branch)?
    else {
        return None;
    };
    let EventSpec::AnyOf(events) = event.as_ref() else {
        return None;
    };
    let [
        EventSpec::Pair {
            event: first,
            objects: Filter::SameObject(Source),
            others: Filter::CardType(CardType::Creature),
        },
        EventSpec::Pair {
            event: second,
            objects: Filter::SameObject(Source),
            others: Filter::CardType(CardType::Creature),
        },
    ] = events.as_slice()
    else {
        return None;
    };
    if !matches!(
        (first, second),
        (ir::PairEvent::Blocks, ir::PairEvent::BecomesBlockedBy)
            | (ir::PairEvent::BecomesBlockedBy, ir::PairEvent::Blocks)
    ) || !unannounced(announcement)
        || !matches!(
            first_strike(body)?,
            ObjectSet::One(ir::ObjectRef::BlockPair(ir::BlockRole::Other))
        )
    {
        return None;
    }
    Some(
        crate::compiler_triggers::combat_relation::combat_delayed_keyword(
            mechanics::fixed_mana(cost)?,
            crate::GrantedKeyword::FirstStrike,
        ),
    )
}

fn attached_payment(event: &EventSpec, body: &ir::Program, host: aura::Host) -> Option<Lowered> {
    if !host.creature() {
        return None;
    }
    let (AbilityController, cost, paid, declined) =
        payment::optional_payment_branches(&body.instructions)?
    else {
        return None;
    };
    if !matches!(
        single_operation(declined)?,
        Operation::Destroy {
            objects: ObjectSet::One(Source),
            regeneration: true,
        }
    ) {
        return None;
    }
    let cost = mechanics::fixed_mana(cost)?;
    let attached = |filter: &Filter| matches!(filter, Filter::SameObject(AttachedTo(source)) if matches!(source.as_ref(), Source));
    match event {
        EventSpec::Activated { players: ir::PlayerSet::All, abilities: Filter::AllOf(filters) }
            if filters.len() == 3
                && filters.iter().any(|f| matches!(f, Filter::OnStack(ir::StackTrait::TapSymbolInCost)))
                && filters.iter().any(|f| matches!(f, Filter::Not(inner) if matches!(inner.as_ref(), Filter::OnStack(ir::StackTrait::Mana))))
                && filters.iter().any(|f| matches!(f, Filter::AbilityOf(source) if attached(source))) =>
        {
            let Operation::Counter {
                objects: ObjectSet::One(ir::ObjectRef::EventStackObject), destination_when: None,
                destination: ir::MovementDestination::OwnersGraveyard(arrival),
            } = single_operation(paid)? else { return None; };
            (arrival.counters.is_empty() && arrival.states.is_empty())
                .then(|| crate::compiler_triggers::attached_triggers::counter_activation_payment(cost))
        }
        EventSpec::AnyOf(events) => {
            let [EventSpec::Object { event: first, objects: left }, EventSpec::Object { event: second, objects: right }] =
                events.as_slice() else { return None; };
            if !attached(left) || !attached(right) || !matches!((first, second),
                (ObjectEvent::Attacks, ObjectEvent::Blocks) | (ObjectEvent::Blocks, ObjectEvent::Attacks))
            { return None; }
            let [
                ir::Instruction::Effect { operation: Operation::SetTapped { objects: ObjectSet::One(EventSubject), tapped: true }, .. },
                ir::Instruction::Effect { operation: Operation::Keyword {
                    actor: ir::PlayerSet::One(AbilityController), action: ir::KeywordAction::RemoveFromCombatUnblocking { object: EventSubject },
                }, .. },
            ] = paid.instructions.as_slice() else { return None; };
            Some(crate::compiler_triggers::attached_triggers::combat_payment(cost))
        }
        _ => None,
    }
}

fn block_first_strike(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    let EventSpec::AnyOf(events) = event else {
        return None;
    };
    let [
        EventSpec::Object {
            event: first,
            objects: Filter::SameObject(Source),
        },
        EventSpec::Object {
            event: second,
            objects: Filter::SameObject(Source),
        },
    ] = events.as_slice()
    else {
        return None;
    };
    if !matches!(
        (first, second),
        (ObjectEvent::Blocks, ObjectEvent::BecomesBlocked)
            | (ObjectEvent::BecomesBlocked, ObjectEvent::Blocks)
    ) {
        return None;
    }
    let (AbilityController, cost, paid, declined) =
        payment::optional_payment_branches(&body.instructions)?
    else {
        return None;
    };
    if !matches!(first_strike(paid)?, ObjectSet::One(Source)) {
        return None;
    }
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = first_strike(declined)?
    else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::AnyOf(related)]
    | [Filter::AnyOf(related), Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        related.as_slice(),
        [
            Filter::BlockedByObject(Source),
            Filter::BlockingObject(Source)
        ] | [
            Filter::BlockingObject(Source),
            Filter::BlockedByObject(Source)
        ]
    ) {
        return None;
    }
    Some(crate::compiler_triggers::source_combat_block_first_strike(
        mechanics::fixed_mana(cost)?,
    ))
}

fn first_strike(branch: &ir::Program) -> Option<&ObjectSet> {
    let Operation::CreateContinuousEffect {
        source: Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: EffectEvaluation::Snapshot,
    } = single_operation(branch)?
    else {
        return None;
    };
    matches!(
        changes.as_slice(),
        [Change::GrantKeyword(ir::Keyword::FirstStrike)]
    )
    .then_some(objects)
}

fn blocked_host_power_damage(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: aura::Host,
) -> Option<Lowered> {
    if !aura_host.creature()
        || !matches!(
            event,
            EventSpec::Object {
                event: ObjectEvent::BecomesBlocked,
                objects: Filter::SameObject(AttachedTo(source)),
            } if matches!(source.as_ref(), Source)
        )
        || !creature_permanent(single_target(announcement)?)
    {
        return None;
    }
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Paid, branch) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !matches!(
        single_operation(body)?,
        Operation::DealDamage {
            source: EventSubject,
            recipients: ir::Recipients::Objects(objects),
            amount: ir::Expr::ObjectProperty {
                object: EventSubject,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            },
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && first_target(objects)
    ) {
        return None;
    }
    no_combat_assignment(branch, |object| matches!(object, EventSubject))?;
    Some(crate::compiler_triggers::attached_blocked_power_damage())
}

fn no_combat_assignment(
    program: &ir::Program,
    subject: impl Fn(&ir::ObjectRef) -> bool,
) -> Option<()> {
    no_assignment_rule(single_operation(program)?, subject)
}

fn no_assignment_rule(
    operation: &Operation,
    subject: impl Fn(&ir::ObjectRef) -> bool,
) -> Option<()> {
    let Operation::CreateContinuousEffect {
        source: Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(object)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: EffectEvaluation::LiveObjects,
    } = operation
    else {
        return None;
    };
    (subject(object)
        && matches!(
            changes.as_slice(),
            [Change::Rule(ir::RuleChange::CombatDamage(
                ir::CombatDamageRule::NoAssignment
            ))]
        ))
    .then_some(())
}

pub(super) fn delayed_unblocked(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, PlayerSet, Recipients};
    let target = single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !super::activation::controlled_creatures(&target.filter)
    {
        return None;
    }
    let Operation::CreateTrigger {
        event,
        announcement,
        body,
        duration: ir::Duration::EndOfTurn,
        once: false,
        intervening_if: None,
    } = single_operation(body)?
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(event.as_ref(), EventSpec::Object {
        event: ObjectEvent::AttacksAndIsNotBlocked,
        objects: Filter::SameObject(object),
    } if watched_target(object))
    {
        return None;
    }
    if let [
        Effect {
            operation: rule, ..
        },
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
        && no_assignment_rule(rule, watched_target).is_some()
    {
        let [placement] = placements.as_slice() else {
            return None;
        };
        if placement.selection.is_some()
            || !matches!(placement.amount, Expr::Constant(1))
            || !matches!(
                placement.recipients,
                Recipients::Objects(ObjectSet::One(Source))
            )
            || super::permanents::counter(&placement.kind)? != crate::CounterKind::Cube
        {
            return None;
        }
        return Some(
            crate::compiler_combat_partition::targeted_unblocked_counter(
                super::activation::fixed_activation(cost, limits)?,
            ),
        );
    }
    let (AbilityController, payment, crate::ResolutionPaymentOutcome::Paid, branch) =
        payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: AbilityController,
            body,
        },
    ] = payment.parts.as_slice()
    else {
        return None;
    };
    if !matches!(single_operation(body)?, Operation::GainLife {
        players: PlayerSet::One(AbilityController),
        amount: Expr::ObjectProperty { object, property: ir::Property::Power, information: ir::Information::CurrentOrLastKnown },
    } if watched_target(object))
    {
        return None;
    }
    no_combat_assignment(branch, watched_target)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_delayed_life_gain::activate(
        activation,
        additional.into_iter().collect(),
        super::spell_program::creature_filter(target)?,
    ))
}

fn watched_target(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}
