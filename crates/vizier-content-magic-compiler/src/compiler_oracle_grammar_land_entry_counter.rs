//! A player who puts a permanent onto the battlefield may pay with a counter.

use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::{
    ir::{
        self, Condition, CostPart, Count, EventSpec, EventZone, Expr, Instruction, ObjectFilter,
        ObjectKind, ObjectRef, ObjectSet, Operation, PlayerEvent, PlayerRef::EventSubject,
        PlayerSet, Recipients, ZoneScope,
    },
    mtg_types::CardType,
};

use super::super::{Lowered, Source, mechanics, single_operation, unannounced};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let EventSpec::Player {
        event: PlayerEvent::PutsOntoBattlefield,
        players: PlayerSet::All,
        objects: Some(ObjectFilter::Subtype(subtype)),
    } = event
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: EventSubject,
                    cost,
                    optional: true,
                },
        },
        Instruction::If {
            condition: Condition::Not(declined),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(declined.as_ref(), Condition::PaymentChosen(paid) if paid.0 == result.0)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let [CostPart::PutCounters(placements)] = cost.parts.as_slice() else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    let Recipients::Objects(ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope: ZoneScope::Shared(EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    }) = &placement.recipients
    else {
        return None;
    };
    if !matches!(placement.kind, CounterKind::PowerToughness(-1, -1))
        || !matches!(placement.amount, Expr::Constant(1))
        || !matches!(&placement.selection, Some(selection)
            if matches!(selection.player, EventSubject)
                && matches!(selection.count, Count::Exactly(Expr::Constant(1))))
        || !matches!(
            filters.as_slice(),
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::ControlledBy(PlayerSet::One(EventSubject))
            ] | [
                ObjectFilter::ControlledBy(PlayerSet::One(EventSubject)),
                ObjectFilter::CardType(CardType::Creature)
            ]
        )
    {
        return None;
    }
    let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(EventSubject)),
        amount: Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(then)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let neutral_pronoun = source
        .clause
        .is_none_or(|text| !text.contains("unless the player puts"));
    let subtype = mechanics::land_label(subtype)?;
    (*amount > 0).then(|| {
        crate::compiler_land_counter_choice::land_entry_counter_or_damage(
            subtype,
            *amount,
            neutral_pronoun,
        )
    })
}
