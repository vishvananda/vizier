//! Bind the object-scoped tails predicate to this procedure's own flips.

use crate::EffectSpec;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, is_source_entry, target_move::permanent_subtype, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Condition, Instruction::Effect, ObjectFilter as Filter, ObjectSet, Operation as Op};
    if !unannounced(announcement) || !is_source_entry(event) {
        return None;
    }
    let [
        Effect {
            operation:
                Op::FlipCoinSeries {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    protocol: ir::CoinProtocol::Uncalled,
                    repetition: ir::CoinRepetition::EachObject(sampled),
                },
            ..
        },
        Effect {
            operation:
                Op::Destroy {
                    objects,
                    regeneration,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (
        ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::AllOf(selection),
        },
        ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::AllOf(tails),
        },
    ) = (sampled, objects)
    else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::Not(excluded)]
    | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]) = selection.as_slice()
    else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::Condition(outcome),
    ]
    | [
        Filter::Condition(outcome),
        Filter::CardType(CardType::Creature),
    ]) = tails.as_slice()
    else {
        return None;
    };
    if !matches!(
        outcome.as_ref(),
        Condition::CoinCameUp {
            player: None,
            outcome: ir::CoinOutcome::Tails
        }
    ) {
        return None;
    }
    let Filter::AnyOf(excluded) = excluded.as_ref() else {
        return None;
    };
    let mut selector = crate::compiler_object_set::creature_selector(None, None);
    selector.excluded_subtypes = excluded
        .iter()
        .map(|filter| {
            let Filter::Subtype(subtype) = filter else {
                return None;
            };
            permanent_subtype(subtype)
        })
        .collect::<Option<_>>()?;
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::DestroyObjectSet {
                method: crate::ObjectSetDestruction::UncalledCoinTails,
                selector,
                conditions: Vec::new(),
                regeneration_allowed: *regeneration,
            }],
        ),
        "trigger.source_enters_uncalled_coins_destroy_tails",
        "random.uncalled_object_coins",
    ))
}
