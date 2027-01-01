use super::{
    CardType, Host, Lowered, Lowering, NodeCapability, NodeTrigger, PermanentType, TYPE,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSubject, event_state, ir, is_attached_host, is_source, spec, vocabulary,
};

#[path = "trigger_damage_watch.rs"]
mod watch;
use watch::damage_watch;

/// The source, or the permanent that the source is attached to, named twice.
fn same_dealer(dealer: &ir::ObjectRef, other: &ir::ObjectRef) -> bool {
    if let (ir::ObjectRef::AttachedTo(dealer), ir::ObjectRef::AttachedTo(other)) = (dealer, other) {
        return same_dealer(dealer, other);
    }
    matches!(
        (dealer, other),
        (ir::ObjectRef::Source, ir::ObjectRef::Source)
    )
}

/// Alternatives that differ only in which permanents receive the damage
/// form one recipient predicate. Grouping still happens once per permanent,
/// including when one permanent satisfies both alternatives (rule 603.2c).
pub(super) fn recipient_alternatives(events: &[ir::EventSpec]) -> Option<ir::DamageEvent> {
    let [ir::EventSpec::Damage(first), _, ..] = events else {
        return None;
    };
    let mut filters = Vec::with_capacity(events.len());
    for event in events {
        let ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Any,
            sources: ir::ObjectFilter::Any,
            recipients: ir::DamageRecipients::Objects(filter),
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
        }) = event
        else {
            return None;
        };
        filters.push(filter.clone());
    }
    Some(ir::DamageEvent {
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::AnyOf(filters)),
        ..first.clone()
    })
}

/// Damage triggers group by source, recipient, or both (rule 603.2c).
pub(super) fn damage_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    damage: &ir::DamageEvent,
) -> Lowered<NodeTrigger> {
    let ir::DamageEvent {
        source_kind,
        sources,
        recipients,
        kind,
        grouping,
        subject,
    } = damage;
    // An emblem is in the command zone, where only the general watch of
    // damage is collected (rule 114.4).
    if lowering.keeps_dealer
        || lowering.origin == crate::oracle_node::context::AbilityOrigin::Emblem
    {
        return damage_watch(lowering, event, damage);
    }
    // An attacking creature deals combat damage to players only as they defend
    // against it (rules 506.2 and 510.1b), so "defending player" of the dealer
    // names no smaller set.
    if matches!(kind, ir::DamageKind::Combat)
        && let ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(
            attacker,
        ))) = recipients
        && let ir::ObjectFilter::SameObject(dealer) = sources
        && same_dealer(dealer, attacker)
    {
        let any = ir::DamageEvent {
            recipients: ir::DamageRecipients::Players(ir::PlayerSet::All),
            ..damage.clone()
        };
        return damage_event(lowering, event, &any);
    }
    // The collector sums combat damage from controlled creature tokens once
    // per damaged player, retaining both the recipient and the total.
    if matches!(source_kind, ir::ObjectKind::Permanent)
        && matches!(kind, ir::DamageKind::Combat)
        && matches!(grouping, ir::DamageGrouping::Recipient)
        && matches!(subject, ir::DamageSubject::Source)
        && matches!(
            recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::All)
        )
        && let ir::ObjectFilter::AllOf(filters) = sources
        && filters.len() == 3
        && filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Creature)))
        && filters.iter().any(|f| matches!(f, ir::ObjectFilter::Token))
        && filters.iter().any(|f| {
            matches!(
                f,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
        && lowering.battlefield_only()
    {
        let mut observed = spec(
            TriggerEventKind::Damage,
            TriggerSubject::ControlledCreatureTokensCombatDamage,
        );
        observed.controller_scope = TriggerControllerScope::SourceController;
        observed.object_filter = Some(TargetSpecPredicate::Player);
        return Ok(NodeTrigger::single(observed, true));
    }
    // One damage event can have several recipients. Only a source-grouped
    // event binds the total dealt to all of them. The Aura's controller
    // receives the player binding even when another player controls the host.
    if matches!(source_kind, ir::ObjectKind::Permanent)
        && matches!(kind, ir::DamageKind::Any)
        && matches!(grouping, ir::DamageGrouping::Source)
        && matches!(subject, ir::DamageSubject::Source)
        && matches!(recipients, ir::DamageRecipients::Any)
    {
        let dealer = if is_source(sources) {
            TriggerSubject::Source
        } else if is_attached_host(sources) && lowering.host_type() == Some(PermanentType::Creature)
        {
            TriggerSubject::AttachedObject
        } else {
            return damage_watch(lowering, event, damage);
        };
        let mut trigger = NodeTrigger::single(spec(TriggerEventKind::Damage, dealer), true);
        trigger.captures = Some(Vec::new());
        return Ok(trigger);
    }
    if matches!(source_kind, ir::ObjectKind::Any)
        && matches!(sources, ir::ObjectFilter::Any)
        && matches!(
            recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        && matches!(kind, ir::DamageKind::Any)
        && matches!(grouping, ir::DamageGrouping::Recipient)
        && matches!(subject, ir::DamageSubject::Recipient)
        && lowering.battlefield_only()
    {
        return Ok(NodeTrigger::single(
            spec(
                TriggerEventKind::Damage,
                TriggerSubject::DamageRecipientController,
            ),
            true,
        ));
    }
    // Effects that observe the source receiving damage see one event
    // even when several sources deal damage to it simultaneously.
    if matches!(source_kind, ir::ObjectKind::Any)
        && matches!(sources, ir::ObjectFilter::Any)
        && let ir::DamageRecipients::Objects(filter) = recipients
        && matches!(kind, ir::DamageKind::Any)
        && matches!(grouping, ir::DamageGrouping::Recipient)
        && matches!(subject, ir::DamageSubject::Recipient)
    {
        if is_attached_host(filter) && lowering.host_type() == Some(PermanentType::Creature) {
            return Ok(NodeTrigger::single(
                spec(
                    TriggerEventKind::Damage,
                    TriggerSubject::DamageRecipientAttachedObject,
                ),
                true,
            ));
        }
        if !is_source(filter) {
            return damage_watch(lowering, event, damage);
        }
        let mut trigger = NodeTrigger::single(
            spec(
                TriggerEventKind::Damage,
                TriggerSubject::DamageRecipientSource,
            ),
            true,
        );
        trigger.captures = Some(Vec::new());
        return Ok(trigger);
    }
    if !matches!(source_kind, ir::ObjectKind::Permanent)
        || !matches!(subject, ir::DamageSubject::Source)
        || !matches!(grouping, ir::DamageGrouping::SourceRecipient)
    {
        return damage_watch(lowering, event, damage);
    }
    if matches!(
        recipients,
        ir::DamageRecipients::Objects(ir::ObjectFilter::CardType(CardType::Creature))
    ) && matches!(kind, ir::DamageKind::Any)
        && is_attached_host(sources)
        && lowering.host_type() == Some(PermanentType::Creature)
        && lowering.battlefield_only()
    {
        let mut event = spec(
            TriggerEventKind::Damage,
            TriggerSubject::AttachedDamageRecipientObject,
        );
        event.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]));
        return Ok(NodeTrigger::single(event, true));
    }
    if matches!(
        recipients,
        ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) && matches!(kind, ir::DamageKind::Any)
        && is_attached_host(sources)
        && lowering.host_type() == Some(PermanentType::Creature)
        && lowering.battlefield_only()
    {
        let mut spec = spec(TriggerEventKind::Damage, TriggerSubject::AttachedObject);
        spec.controller_scope = TriggerControllerScope::SourceController;
        spec.object_filter = Some(TargetSpecPredicate::Player);
        return Ok(NodeTrigger::single(spec, true));
    }
    let player = if matches!(
        recipients,
        ir::DamageRecipients::Players(ir::PlayerSet::All)
    ) {
        TargetSpecPredicate::Player
    } else if matches!(
        recipients,
        ir::DamageRecipients::Players(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
    ) {
        TargetSpecPredicate::OpponentPlayer
    } else {
        return damage_watch(lowering, event, damage);
    };
    let mut trigger = spec(TriggerEventKind::Damage, TriggerSubject::Any);
    if is_source(sources) {
        trigger.subject = if matches!(kind, ir::DamageKind::Combat) {
            TriggerSubject::SourceCombatDamage
        } else if matches!(kind, ir::DamageKind::Any) {
            TriggerSubject::Source
        } else {
            return damage_watch(lowering, event, damage);
        };
    } else if is_attached_host(sources) && lowering.host_type() == Some(PermanentType::Creature) {
        // Both combat subjects capture the damaged player. Only the
        // enchanted-creature observer requires the source to be an Aura.
        if matches!(kind, ir::DamageKind::Combat) && lowering.host == Some(Host::EquippedCreature) {
            if player != TargetSpecPredicate::Player {
                return damage_watch(lowering, event, damage);
            }
            trigger.subject = TriggerSubject::AttachedCombatDamageRecipient;
        } else if matches!(kind, ir::DamageKind::Combat) {
            trigger.subject = TriggerSubject::AttachedCreatureCombatDamage;
            trigger.controller_scope = TriggerControllerScope::SourceController;
        } else if matches!(kind, ir::DamageKind::Any)
            && player == TargetSpecPredicate::Player
            && lowering.host == Some(Host::Typed(PermanentType::Creature))
            && lowering.battlefield_only()
        {
            trigger.subject = TriggerSubject::AttachedCreatureDamage;
            trigger.controller_scope = TriggerControllerScope::SourceController;
        } else if matches!(kind, ir::DamageKind::Any)
            && player == TargetSpecPredicate::OpponentPlayer
        {
            trigger.subject = TriggerSubject::AttachedObject;
            trigger.controller_scope = TriggerControllerScope::SourceController;
        } else {
            return damage_watch(lowering, event, damage);
        }
    } else if matches!(kind, ir::DamageKind::Combat)
        && player == TargetSpecPredicate::Player
        && lowering.battlefield_only()
        && vocabulary::controlled_creatures(sources)
    {
        trigger.subject = TriggerSubject::ControlledCreatureCombatDamage;
        trigger.controller_scope = TriggerControllerScope::SourceController;
    } else if matches!(kind, ir::DamageKind::Combat)
        && player == TargetSpecPredicate::Player
        && lowering.battlefield_only()
        && event_state::controlled_enchanted_creature(sources)
    {
        trigger.subject = TriggerSubject::ControlledEnchantedCreatureCombatDamage;
        trigger.controller_scope = TriggerControllerScope::SourceController;
    } else if matches!(kind, ir::DamageKind::Combat)
        && player == TargetSpecPredicate::Player
        && let Some(name) = vocabulary::controlled_creature_subtype(sources)
    {
        // Catalog linking interns this name as the combat source role.
        // The event still supplies the player who took damage.
        trigger.controller_scope = TriggerControllerScope::SourceController;
        trigger.observation_condition =
            Some(TriggerObservationCondition::ControlledCombatDamageSourceSubtype(name.to_owned()));
    } else {
        return damage_watch(lowering, event, damage);
    }
    trigger.object_filter = Some(player);
    Ok(NodeTrigger::single(trigger, true))
}
