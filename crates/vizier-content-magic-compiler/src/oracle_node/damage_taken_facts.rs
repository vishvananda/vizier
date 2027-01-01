//! "An opponent was dealt combat damage this turn": the damage that one player
//! was dealt, by combat or not, as facts of that player (rules 120.2 and
//! 120.3).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::PlayerFact;

/// The facts whose sum is `measure` of the damage events that `damage` names,
/// and the players it asks about. Each event is one source and one recipient.
/// A filter of the sources has no record. During a player visit both amounts
/// belong to that member, so their sum never pools different opponents.
/// Outside the visit the existing damage query handles unqualified totals.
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
        ir::DamageKind::Any
            if !amount || matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(_))) =>
        {
            Some(vec![(combat, players), (other, players)])
        }
        ir::DamageKind::Any
        | ir::DamageKind::Excess
        | ir::DamageKind::ExcessNoncombat
        | ir::DamageKind::Prevented => None,
    }
}

#[cfg(test)]
mod tests {
    use super::ir;
    use crate::oracle_node::{bindings::Scope, context::Lowering, values};
    use vizier_rules::{Operation, PlayerFact, ProgramKind, QueryKind, ValueType};

    #[test]
    fn turn_damage_adds_both_amounts_for_the_same_bound_recipient() {
        let total = |binding, window| ir::Expr::EventHistory {
            event: Box::new(ir::EventSpec::Damage(ir::DamageEvent {
                kind: ir::DamageKind::Any,
                source_kind: ir::ObjectKind::Any,
                sources: ir::ObjectFilter::Any,
                recipients: ir::DamageRecipients::Players(ir::PlayerSet::One(
                    ir::PlayerRef::Bound(ir::LoopBinding(binding)),
                )),
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Recipient,
            })),
            measure: ir::HistoryMeasure::TotalAmount,
            window,
        };
        let read = |scope: &mut Scope, expression: &ir::Expr| {
            values::lower_int(&mut Lowering::default(), scope, expression)
        };
        let expr = total(7, ir::HistoryWindow::ThisTurn);
        let mut scope = Scope::default();
        scope.emitter.read_only();
        assert!(read(&mut scope, &expr).is_err());
        let member = scope.emitter.parameter(ValueType::Player);
        scope.loop_player = Some((7, member));
        assert!(read(&mut scope, &total(8, ir::HistoryWindow::ThisTurn)).is_err());
        assert!(read(&mut scope, &total(7, ir::HistoryWindow::LastTurn)).is_err());
        let amount = read(&mut scope, &expr).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { out: combat, value: first },
            Operation::Query { kind: QueryKind::PlayerFact, inputs: a, out: left },
            Operation::ConstInt { out: other, value: second },
            Operation::Query { kind: QueryKind::PlayerFact, inputs: b, out: right },
            Operation::CheckedAdd { out, left: x, right: y },
            Operation::Return,
        ] if *first == i64::from(PlayerFact::CombatDamageTaken.tag())
            && *second == i64::from(PlayerFact::NoncombatDamageTaken.tag())
            && a.as_slice() == [member, *combat] && b.as_slice() == [member, *other]
            && left == x && right == y && *out == amount));
    }

    #[test]
    fn an_intervening_damage_total_enables_player_history_for_both_checks() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_content_magic::{ReleaseFlags, any_operation};

        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let compile = |text| {
            let source = probe_source("Creature — Phoenix", text);
            let (path, outcome) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node);
            let card = outcome.unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            (card, ReleaseFlags::of(&catalog))
        };
        let (_, plain) = compile("At the beginning of your end step, draw a card.");
        assert!(!plain.tracks_player_acts());
        let (card, flags) = compile(
            "At the beginning of your end step, if an opponent was dealt 3 or more damage this turn, you may pay {R}. If you do, return this card from your graveyard to the battlefield.",
        );
        assert!(flags.tracks_player_acts());
        let condition = card.abilities[0].condition_program.as_ref().unwrap();
        assert_eq!(condition.kind, ProgramKind::TriggerCondition);
        assert!(any_operation(&condition.operations, &|op| {
            let Operation::ForEach {
                item, operations, ..
            } = op
            else {
                return false;
            };
            any_operation(operations, &|op| {
                matches!(op, Operation::Query {
                    kind: QueryKind::PlayerFact, inputs, ..
                } if inputs.first() == Some(item))
            })
        }));
    }
}
