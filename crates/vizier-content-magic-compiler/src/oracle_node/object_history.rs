//! History predicates on individual battlefield candidates (rules 508.1
//! and 602.2). Keep the identity and the time window together.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

/// A history predicate in a conjunction can refine the other term. Under
/// a disjunction or negation, applying it to the result would be unsound.
fn conjunction(filter: &ir::ObjectFilter) -> Option<(&ir::ObjectFilter, &ir::ObjectFilter)> {
    let ir::ObjectFilter::AllOf(members) = filter else {
        return None;
    };
    match members.as_slice() {
        [history @ ir::ObjectFilter::History { .. }, other]
        | [other, history @ ir::ObjectFilter::History { .. }] => Some((history, other)),
        _ => None,
    }
}

/// The restriction reads the previous turn of each candidate's controller.
/// The restriction itself supplies the history check, so its selector is
/// the whole set of creatures.
pub(super) fn previous_attack(filter: &ir::ObjectFilter) -> bool {
    matches!(conjunction(filter), Some((ir::ObjectFilter::History {
        event: ir::ObjectHistory::Attacked,
        window: ir::ObjectWindow::LastTurnOf(ir::PlayerRef::ControllerOf(candidate)),
    }, ir::ObjectFilter::CardType(CardType::Creature))) if matches!(candidate.as_ref(), ir::ObjectRef::Candidate))
}

/// The remaining term is lowered by the normal battlefield predicate owner.
pub(super) fn tapped_for_event_subject(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
    match conjunction(filter)? {
        (
            ir::ObjectFilter::History {
                event: ir::ObjectHistory::TappedToPayFor(ir::ObjectRef::EventSubject),
                window: ir::ObjectWindow::ThisTurn,
            },
            other,
        ) => Some(other),
        _ => None,
    }
}

/// A battlefield land selected by source-specific counter history.
/// Both history predicates must use the removal's counter kind.
pub(super) fn marked_land_history(objects: &ir::ObjectSet, counter: crate::CounterKind) -> bool {
    use ir::{ObjectFilter as Filter, ObjectHistory, ObjectRef, ObjectWindow};
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(terms),
    } = objects
    else {
        return false;
    };
    let put = |term: &Filter| {
        matches!(term, Filter::History {
        event: ObjectHistory::CountersPutWith { kind, with: ObjectRef::Source }, window: ObjectWindow::ThisGame,
    } if super::vocabulary::resolved_counter(kind) == Some(counter))
    };
    let removed = |term: &Filter| {
        matches!(term, Filter::Not(inner) if matches!(inner.as_ref(), Filter::History {
        event: ObjectHistory::CountersRemovedWith { kind, with: ObjectRef::Source }, window: ObjectWindow::ThisGame,
    } if super::vocabulary::resolved_counter(kind) == Some(counter)))
    };
    terms.len() == 3
        && terms.iter().any(put)
        && terms.iter().any(removed)
        && terms.iter().any(|term| {
            matches!(
                term,
                Filter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::super::{CompilePath, tests::probe_source};
    use vizier_rules::{Operation, SelectorKind, ValueType};

    #[test]
    fn tapping_to_pay_uses_the_departed_source_as_the_history_key() {
        let mut card = probe_source(
            "Creature — Wall",
            "When this creature dies, destroy all Merfolk tapped this turn to pay for its abilities.",
        );
        card.power = Some("1".into());
        card.toughness = Some("2".into());
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, compiled) = grammar.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node);
        let compiled = compiled.unwrap();
        let program = &compiled.abilities[0].program;
        let [source] = program.parameters.as_slice() else {
            panic!("expected one history source")
        };
        assert_eq!(source.value_type, ValueType::Object);
        assert!(program.operations.iter().any(|op| matches!(
            op, Operation::Select { selector: SelectorKind::ObjectsInSetTappedForAbilityThisTurn, inputs, .. }
            if inputs.len() == 2 && inputs[1] == *source
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn history_cannot_substitute_a_live_source_or_a_different_controller() {
        use super::super::{bindings::Bindings, emit::Emitter};
        use super::{CardType, ir, previous_attack};
        let mut emitter = Emitter::default();
        for mut bindings in [Bindings::default(), Bindings::with_source()] {
            assert!(bindings.departed_subject(&mut emitter).is_none());
        }
        let wrong_turn = ir::ObjectFilter::History {
            event: ir::ObjectHistory::Attacked,
            window: ir::ObjectWindow::LastTurnOf(ir::PlayerRef::AbilityController),
        };
        let creature = ir::ObjectFilter::CardType(CardType::Creature);
        assert!(!previous_attack(&ir::ObjectFilter::AllOf(vec![
            wrong_turn, creature
        ])));
    }
}
