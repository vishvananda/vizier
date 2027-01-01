//! The general damage observer. The source filter and the damaged permanent
//! filter are each the shared object predicate. The watch names the grouping,
//! the damaged players, the kind of damage and the kind of source.
use super::{
    Lowered, Lowering, NodeCapability, NodeTrigger, PermanentType, TYPE, TargetSpecPredicate,
    TriggerEventKind, TriggerObservationCondition, TriggerSubject, ir, is_attached_host, spec,
};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::Refused;
use crate::oracle_node::{filter, targets};
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::{
    DamageDealer, DamageKindFilter, DamageRecorded, DamageWatch, DamageWatchGrouping,
    DamagedPlayers,
};

/// "Whenever SOURCES deal damage to RECIPIENTS" (rules 120.1 and 603.2c).
pub(super) fn damage_watch(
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
    // A card in a graveyard watches too (rule 113.6k).
    if !lowering.battlefield_only() && !lowering.graveyard_only() {
        return Err(refuse(
            lowering,
            event,
            "damage observer outside the battlefield",
        ));
    }
    let kind = match kind {
        ir::DamageKind::Any => DamageKindFilter::Any,
        ir::DamageKind::Combat => DamageKindFilter::Combat,
        ir::DamageKind::Noncombat => DamageKindFilter::Noncombat,
        ir::DamageKind::Excess => DamageKindFilter::Excess,
        ir::DamageKind::ExcessNoncombat => DamageKindFilter::ExcessNoncombat,
        // The damage event does not record prevented damage.
        ir::DamageKind::Prevented => {
            return Err(refuse(
                lowering,
                event,
                "prevented damage in the damage event",
            ));
        }
    };
    let grouping = match grouping {
        ir::DamageGrouping::SourceRecipient => DamageWatchGrouping::EachPair,
        ir::DamageGrouping::Source => DamageWatchGrouping::EachSource,
        ir::DamageGrouping::Recipient => DamageWatchGrouping::EachRecipient,
        ir::DamageGrouping::Batch => DamageWatchGrouping::Batch,
        ir::DamageGrouping::SourceController => {
            return Err(refuse(
                lowering,
                event,
                "damage grouped by the controller of its sources",
            ));
        }
    };
    let attached = is_attached_host(sources);
    let dealer = match source_kind {
        ir::ObjectKind::Any | ir::ObjectKind::Permanent
            if attached && lowering.host_type() == Some(PermanentType::Creature) =>
        {
            DamageDealer::AttachedHost
        }
        ir::ObjectKind::Any if !attached => DamageDealer::Object,
        ir::ObjectKind::Permanent if !attached => DamageDealer::Permanent,
        ir::ObjectKind::Spell if !attached => DamageDealer::Spell,
        ir::ObjectKind::Any
        | ir::ObjectKind::Permanent
        | ir::ObjectKind::Spell
        | ir::ObjectKind::Card
        | ir::ObjectKind::Ability => {
            return Err(refuse(lowering, event, "this kind of damage source"));
        }
    };
    let source_filter = if dealer == DamageDealer::AttachedHost {
        None
    } else {
        lowering.field("sources", |lowering| {
            object_predicate(lowering, event, sources, true)
        })?
    };
    let (players, permanents, damaged) = match recipients {
        ir::DamageRecipients::Any => (DamagedPlayers::Any, true, None),
        ir::DamageRecipients::Players(players) => {
            (damaged_players(lowering, event, players)?, false, None)
        }
        ir::DamageRecipients::Objects(objects) => (
            DamagedPlayers::Excluded,
            true,
            lowering.field("recipients", |lowering| {
                object_predicate(lowering, event, objects, false)
            })?,
        ),
        ir::DamageRecipients::ObjectsAndPlayers { objects, players } => (
            damaged_players(lowering, event, players)?,
            true,
            lowering.field("recipients", |lowering| {
                object_predicate(lowering, event, objects, false)
            })?,
        ),
        ir::DamageRecipients::Target { .. } | ir::DamageRecipients::Targets(_) => {
            return Err(refuse(lowering, event, "targets as damage recipients"));
        }
    };
    let watch = DamageWatch {
        grouping,
        players,
        permanents,
        kind,
        dealer,
        recorded: DamageRecorded::Nothing,
    };
    // The excess of a permanent is not shared out between its sources.
    if !watch.excess_is_named() || watch.watches_excess() && source_filter.is_some() {
        return Err(refuse(lowering, event, "excess damage of named sources"));
    }
    let mut trigger = spec(
        TriggerEventKind::Damage,
        TriggerSubject::MatchingDamage(watch),
    );
    trigger.object_filter = source_filter;
    trigger.observation_condition =
        damaged.map(|predicate| TriggerObservationCondition::DamagedPermanent(Box::new(predicate)));
    let mut node = NodeTrigger::single(trigger, true);
    // Both subject words describe the same observation. They differ in the
    // object that the body can name.
    node.damage_subject = Some(*subject);
    Ok(node)
}

fn refuse(lowering: &mut Lowering, event: &ir::EventSpec, gap: &'static str) -> Refused {
    lowering.refuse(TYPE, event, NodeCapability::Engine(gap))
}

fn damaged_players(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
) -> Lowered<DamagedPlayers> {
    if matches!(players, ir::PlayerSet::All) {
        Ok(DamagedPlayers::Any)
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Ok(DamagedPlayers::Opponents)
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Ok(DamagedPlayers::Controller)
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(aura))
            if matches!(aura.as_ref(), ir::ObjectRef::Source)
    ) {
        Ok(DamagedPlayers::Attached)
    } else if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) {
        Ok(DamagedPlayers::Others)
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::OwnerOf(source))
            if matches!(source.as_ref(), ir::ObjectRef::Damage(ir::DamageSubject::Source))
    ) {
        Ok(DamagedPlayers::SourceOwner)
    } else if let ir::PlayerSet::Matching { binding, condition } = players
        && more_lands_than_you(binding.0, condition)
    {
        Ok(DamagedPlayers::MoreLands)
    } else {
        // The watch compares a player with the ability's controller or with
        // the player that its source enchants.
        Err(refuse(lowering, event, "this damaged player relation"))
    }
}

/// "A player who controls more lands than you", with the player bound.
fn more_lands_than_you(player: u32, condition: &ir::Condition) -> bool {
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value,
            },
    } = condition
    else {
        return false;
    };
    let lands_of = |count: &ir::Expr, of: &dyn Fn(&ir::PlayerRef) -> bool| {
        let ir::Expr::CountObjects(objects) = count else {
            return false;
        };
        let ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::AllOf(atoms),
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
        } = objects.as_ref()
        else {
            return false;
        };
        matches!(
            atoms.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Land),
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(controller)),
            ] if of(controller)
        )
    };
    lands_of(
        left,
        &|one| matches!(one, ir::PlayerRef::Bound(bound) if bound.0 == player),
    ) && lands_of(value, &|one| {
        matches!(one, ir::PlayerRef::AbilityController)
    })
}

/// The predicate that the observer tests on a source or a damaged permanent,
/// or `None` for a filter that every object satisfies.
fn object_predicate(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    dealer: bool,
) -> Lowered<Option<TargetSpecPredicate>> {
    if matches!(objects, ir::ObjectFilter::Any) {
        return Ok(None);
    }
    // Damage recipients are live when the collector tests them, before
    // lethal damage removes creatures or ends a pair. Only a damage source
    // can require last known information here.
    let read = if dealer {
        filter::lower_reading
    } else {
        filter::lower_target_reading
    };
    let lowered = read(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            attached: dealer,
            ..filter::Reads::default()
        },
        objects,
    )?;
    if lowered.zone.is_some() {
        return Err(refuse(lowering, event, "zone of a damage event object"));
    }
    match targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered) {
        Some((_, predicate)) => Ok(Some(predicate)),
        None => Err(refuse(lowering, event, "damage event object filter")),
    }
}
