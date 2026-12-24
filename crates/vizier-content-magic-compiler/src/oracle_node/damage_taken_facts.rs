//! "An opponent was dealt combat damage this turn": the damage that one player
//! was dealt, by combat or not, as facts of that player (rules 120.2 and
//! 120.3).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::PlayerFact;

/// The facts whose sum is `measure` of the damage events that `damage` names,
/// and the players it asks about. Each event is one source and one recipient.
/// A filter of the sources has no record. The total of damage of any kind is
/// the damage history's own read.
pub(super) fn facts<'a>(
    damage: &'a ir::DamageEvent,
    measure: &ir::HistoryMeasure,
) -> Option<Vec<(PlayerFact, &'a ir::PlayerSet)>> {
    let ir::DamageEvent {
        kind,
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Players(players),
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    } = damage
    else {
        return None;
    };
    let amount = match measure {
        ir::HistoryMeasure::TotalAmount => true,
        ir::HistoryMeasure::Occurrences => false,
        ir::HistoryMeasure::DistinctSources
        | ir::HistoryMeasure::MostFromOneSource
        | ir::HistoryMeasure::DistinctCauses
        | ir::HistoryMeasure::Property(..)
        | ir::HistoryMeasure::Distinct(_) => return None,
    };
    let combat = if amount {
        PlayerFact::CombatDamageTaken
    } else {
        PlayerFact::CombatDamageEvents
    };
    let other = if amount {
        PlayerFact::NoncombatDamageTaken
    } else {
        PlayerFact::NoncombatDamageEvents
    };
    match kind {
        ir::DamageKind::Combat => Some(vec![(combat, players)]),
        ir::DamageKind::Noncombat => Some(vec![(other, players)]),
        ir::DamageKind::Any if !amount => Some(vec![(combat, players), (other, players)]),
        ir::DamageKind::Any
        | ir::DamageKind::Excess
        | ir::DamageKind::ExcessNoncombat
        | ir::DamageKind::Prevented => None,
    }
}
