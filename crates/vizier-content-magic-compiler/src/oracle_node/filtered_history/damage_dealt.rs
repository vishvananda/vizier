//! "A player was dealt combat damage by a Zombie this turn", "three or more
//! sources you controlled dealt damage this turn": the damage of this turn
//! read by what its source was as it dealt it (rules 120.3 and 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{DamageSourceRole, DamagedRole, HistoryEvent, HistoryReduction, Register};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{Counted, emit};

/// Whether this measure of this damage is read from the record of the sources.
/// The damage that any source dealt to players is a fact of the player.
pub(in crate::oracle_node) fn takes(event: &ir::EventSpec, measure: &ir::HistoryMeasure) -> bool {
    let ir::EventSpec::Damage(damage) = event else {
        return false;
    };
    let ir::DamageEvent {
        kind,
        source_kind,
        sources,
        recipients,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: _,
    } = damage
    else {
        return false;
    };
    if combat(kind).is_err() || role(source_kind).is_none() {
        return false;
    }
    let any_source = matches!(
        (source_kind, sources),
        (ir::ObjectKind::Any, ir::ObjectFilter::Any)
    );
    // The total by the permanent type of the source has its own read.
    let by_type = matches!(
        (kind, source_kind, sources, recipients, measure),
        (
            ir::DamageKind::Any,
            ir::ObjectKind::Permanent,
            ir::ObjectFilter::CardType(_),
            ir::DamageRecipients::Players(ir::PlayerSet::One(_)),
            ir::HistoryMeasure::TotalAmount,
        )
    );
    let by_source = matches!(
        measure,
        ir::HistoryMeasure::DistinctSources | ir::HistoryMeasure::MostFromOneSource
    );
    match recipients {
        ir::DamageRecipients::Any => reduction(measure).is_some(),
        ir::DamageRecipients::Players(_) => {
            reduction(measure).is_some() && (by_source || !any_source) && !by_type
        }
        ir::DamageRecipients::Target { .. }
        | ir::DamageRecipients::Objects(_)
        | ir::DamageRecipients::ObjectsAndPlayers { .. }
        | ir::DamageRecipients::Targets(_) => false,
    }
}

/// The turn history has no record of this kind of damage.
struct NoRecord;

/// Whether only combat damage counts, only other damage, or both.
fn combat(kind: &ir::DamageKind) -> Result<Option<bool>, NoRecord> {
    match kind {
        ir::DamageKind::Any => Ok(None),
        ir::DamageKind::Combat => Ok(Some(true)),
        ir::DamageKind::Noncombat => Ok(Some(false)),
        ir::DamageKind::Excess | ir::DamageKind::ExcessNoncombat | ir::DamageKind::Prevented => {
            Err(NoRecord)
        }
    }
}

fn role(kind: &ir::ObjectKind) -> Option<DamageSourceRole> {
    match kind {
        ir::ObjectKind::Any => Some(DamageSourceRole::Any),
        ir::ObjectKind::Permanent => Some(DamageSourceRole::Permanent),
        ir::ObjectKind::Spell => Some(DamageSourceRole::Spell),
        ir::ObjectKind::Card | ir::ObjectKind::Ability => None,
    }
}

fn reduction(measure: &ir::HistoryMeasure) -> Option<HistoryReduction> {
    match measure {
        ir::HistoryMeasure::Occurrences => Some(HistoryReduction::Count),
        ir::HistoryMeasure::TotalAmount => Some(HistoryReduction::Amount),
        ir::HistoryMeasure::DistinctSources => Some(HistoryReduction::DistinctSources),
        ir::HistoryMeasure::MostFromOneSource => Some(HistoryReduction::MostFromOneSource),
        ir::HistoryMeasure::DistinctCauses
        | ir::HistoryMeasure::Property(..)
        | ir::HistoryMeasure::Distinct(_) => None,
    }
}

/// The number that `measure` makes of the damage that `event` names.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
    measure: &ir::HistoryMeasure,
) -> Lowered<Register> {
    let refused = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Expr", expr, NodeCapability::Engine(gap))
    };
    let ir::EventSpec::Damage(ir::DamageEvent {
        kind,
        source_kind,
        sources,
        recipients,
        grouping: _,
        subject: _,
    }) = event
    else {
        return Err(refused(lowering, "record of this event"));
    };
    let (Ok(combat), Some(source), Some(reduction)) =
        (combat(kind), role(source_kind), reduction(measure))
    else {
        return Err(refused(lowering, "record of this event"));
    };
    let (to, player) = match recipients {
        ir::DamageRecipients::Any => (DamagedRole::Anything, None),
        ir::DamageRecipients::Players(ir::PlayerSet::All) => (DamagedRole::AnyPlayer, None),
        ir::DamageRecipients::Players(players) => {
            let player = lowering.field("event", |lowering| {
                super::super::players::lower_single_player(lowering, scope, players)
            })?;
            (DamagedRole::ThePlayer, Some(player))
        }
        ir::DamageRecipients::Target { .. }
        | ir::DamageRecipients::Objects(_)
        | ir::DamageRecipients::ObjectsAndPlayers { .. }
        | ir::DamageRecipients::Targets(_) => {
            return Err(refused(
                lowering,
                "damage record of these sources or recipients",
            ));
        }
    };
    let counted = Counted {
        event: HistoryEvent::DamageDealt { combat, source, to },
        objects: sources,
        actor: None,
    };
    emit(lowering, scope, &refused, counted, reduction, player)
}
