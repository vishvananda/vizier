//! Counts of this turn's moves and casts, and their near misses.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{HistoryMoveQuery, HistoryZone, ObjectPredicate, Operation};

type Counted = (HistoryMoveQuery, Option<ObjectPredicate>);

fn collect(operations: &[Operation], counted: &mut Vec<Counted>) {
    for operation in operations {
        if let Operation::CountMoves {
            moves, predicate, ..
        } = operation
        {
            counted.push((*moves, predicate.clone()));
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            collect(then_operations, counted);
            collect(else_operations, counted);
        }
        if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            collect(operations, counted);
        }
    }
}

/// The counts of the card's programs, or none when it is refused.
fn counts(type_line: &str, text: &str) -> Option<Vec<Counted>> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut counted = Vec::new();
    for program in &catalog.programs {
        collect(&program.operations, &mut counted);
    }
    Some(counted)
}

fn atom(predicate: Option<&ObjectPredicate>, found: impl Fn(&ObjectPredicate) -> bool) -> bool {
    let mut any = false;
    if let Some(predicate) = predicate {
        predicate.visit(&mut |atom| any |= found(atom));
    }
    any
}

fn another(predicate: Option<&ObjectPredicate>) -> bool {
    atom(predicate, |atom| {
        matches!(atom, ObjectPredicate::SameObject(_))
    })
}

fn moves(from: Option<HistoryZone>, to: Option<HistoryZone>) -> HistoryMoveQuery {
    HistoryMoveQuery::moves(from, to)
}

#[test]
fn zone_changes_lower_to_one_count_of_moves() {
    use HistoryZone::{Battlefield, Graveyard, Hand};
    for (type_line, text, expected) in [
        (
            "Instant",
            "Draw two cards.\nLandfall — If you had a land enter the battlefield under your control this turn, draw three cards instead.",
            moves(None, Some(Battlefield)),
        ),
        (
            "Creature",
            "At the beginning of your end step, if another creature entered the battlefield under your control this turn, surveil 1.",
            moves(None, Some(Battlefield)),
        ),
        (
            "Creature — Zubera",
            "When this creature dies, draw a card for each Zubera that died this turn.",
            moves(Some(Battlefield), Some(Graveyard)),
        ),
        (
            "Creature",
            "At the beginning of each end step, if a card left your graveyard this turn, create a Treasure token.",
            moves(Some(Graveyard), None),
        ),
        (
            "Creature",
            "At the beginning of each end step, if a creature card was put into your graveyard from anywhere this turn, create a 1/1 red Devil creature token.",
            moves(None, Some(Graveyard)),
        ),
        (
            "Creature",
            "At the beginning of your end step, if a permanent was put into your hand from the battlefield this turn, draw a card.",
            moves(Some(Battlefield), Some(Hand)),
        ),
    ] {
        let counted = counts(type_line, text).unwrap_or_else(|| panic!("refused: {text}"));
        assert!(
            counted.iter().any(|(found, _)| *found == expected),
            "{text}: {counted:?}"
        );
    }
}

#[test]
fn a_resolving_spell_excludes_itself_from_another() {
    for (type_line, text) in [
        (
            "Instant",
            "Node Probe deals 2 damage to any target. If you've cast another spell this turn, draw a card.",
        ),
        (
            "Sorcery",
            "Draw a card, then draw a card for each other instant and sorcery spell you've cast this turn.",
        ),
        (
            "Creature",
            "When this creature enters, draw a card if you've cast another blue spell this turn.",
        ),
    ] {
        let counted = counts(type_line, text).unwrap_or_else(|| panic!("refused: {text}"));
        assert!(
            counted.iter().any(|(found, predicate)| {
                *found == moves(None, Some(HistoryZone::Stack)) && another(predicate.as_ref())
            }),
            "{text}: {counted:?}"
        );
    }
}

/// The spell has no record while its cost is determined (rule 601.2f), so
/// "another" adds no identity test.
#[test]
fn a_cost_counts_the_recorded_casts() {
    let text =
        "This spell costs {2} less to cast if you've cast another spell this turn.\nDraw a card.";
    let counted = counts("Instant", text).expect("lowers");
    assert!(
        counted.iter().any(|(found, predicate)| {
            *found == moves(None, Some(HistoryZone::Stack)) && !another(predicate.as_ref())
        }),
        "{counted:?}"
    );
}

#[test]
fn a_hand_cast_names_the_origin() {
    let text = "At the beginning of your end step, if you haven't cast a spell from your hand this turn, draw a card.";
    let counted = counts("Creature", text).expect("lowers");
    let expected = moves(Some(HistoryZone::Hand), Some(HistoryZone::Stack));
    assert!(
        counted.iter().any(|(found, _)| *found == expected),
        "{counted:?}"
    );
}

#[test]
fn a_characteristic_a_move_does_not_keep_is_refused() {
    let text = "At the beginning of your end step, if a creature with flying entered the battlefield under your control this turn, draw a card.";
    assert!(counts("Creature", text).is_some(), "refused: {text}");
    let text = "At the beginning of your end step, if a creature with a counter on it entered the battlefield under your control this turn, draw a card.";
    assert!(counts("Creature", text).is_none(), "lowered: {text}");
}

/// The private choice of a targeted player resumes with any count that the
/// game shows to all, one of past events too.
#[test]
fn a_targeted_discard_reads_a_count_of_past_events() {
    let text = "When this creature dies, target opponent discards a card for each Zubera that died this turn.";
    let counted = counts("Creature", text).expect("lowers");
    let expected = moves(Some(HistoryZone::Battlefield), Some(HistoryZone::Graveyard));
    assert!(
        counted.iter().any(|(found, _)| *found == expected),
        "{counted:?}"
    );
}
