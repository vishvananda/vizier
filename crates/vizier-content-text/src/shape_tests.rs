use crate::grammar::Row;
use crate::shape::{event_clause, framed, infix, named_event_clause, named_infix};

// The phrases below are a test dialect; base declares none.
const OPENINGS: &[Row<u8>] = &[Row::new("Fetch ", 1), Row::new("Fetch all ", 2)];
const CLOSINGS: &[Row<u8>] = &[Row::new(" now.", 1), Row::new(".", 2)];
const WHEN: &[Row<()>] = &[Row::new("When ", ())];
const EVENTS: &[Row<u8>] = &[Row::new(" arrives, ", 1), Row::new(" arrives here, ", 2)];

#[test]
fn framed_operands_take_the_longest_rows_and_refuse_empty_operands() {
    assert_eq!(
        framed("Fetch all tools now.", OPENINGS, CLOSINGS),
        Some((&2, "tools", &1))
    );
    assert_eq!(
        framed("Fetch a tool.", OPENINGS, CLOSINGS),
        Some((&1, "a tool", &2))
    );
    assert_eq!(framed("Fetch .", OPENINGS, CLOSINGS), None);
    assert_eq!(framed("Bring a tool.", OPENINGS, CLOSINGS), None);
    assert_eq!(framed("Fetch a tool", OPENINGS, CLOSINGS), None);
}

#[test]
fn infixes_split_at_the_first_occurrence_with_both_sides_present() {
    let rows = [Row::new(" meets ", ())];
    assert_eq!(
        infix("A meets B meets C", &rows),
        Some(("A", &(), "B meets C"))
    );
    assert_eq!(infix(" meets B", &rows), None);
    assert_eq!(
        named_infix("A meets B meets C", "A meets B", &rows),
        Some((&(), "C"))
    );
    assert_eq!(named_infix("A meets B meets ", "A meets B", &rows), None);
}

#[test]
fn event_clauses_keep_subjects_bodies_and_offsets() {
    let text = "When the courier arrives here, open the gate.";
    let clause = event_clause(text, WHEN, EVENTS).unwrap();
    assert_eq!(clause.subject, "the courier");
    assert_eq!(*clause.event, 2);
    assert_eq!(&text[clause.body_start..], clause.body);
    assert!(event_clause("When the courier arrives, ", WHEN, EVENTS).is_none());
    assert!(event_clause("When arrives, open the gate.", WHEN, EVENTS).is_none());
    let named = "When Arrives, Again arrives, open the gate.";
    let clause = named_event_clause(named, WHEN, "Arrives, Again", EVENTS).unwrap();
    assert_eq!(
        (clause.subject, *clause.event, clause.body),
        ("Arrives, Again", 1, "open the gate.")
    );
    assert_eq!(&named[clause.body_start..], clause.body);
}

#[test]
fn cost_symbols_keep_exact_spans_and_refuse_malformed_or_unbounded_lists() {
    let text = "{2}{Steam}, {T}";
    let values = crate::cost::cost_symbols(text, 3).unwrap();
    assert_eq!(values, vec![(0, "{2}"), (3, "{Steam}"), (12, "{T}")]);
    for text in ["", "{2", "2}", "{2}, ", "{2} {T}", "{2}, {T}tail", "{2}, x"] {
        assert!(crate::cost::cost_symbols(text, 3).is_none(), "{text}");
    }
    assert!(crate::cost::cost_symbols("{2}{Steam}{T}", 2).is_none());
}

#[test]
fn signed_decimals_need_an_explicit_sign() {
    assert_eq!(crate::number::signed_decimal("+2"), Some(2));
    assert_eq!(crate::number::signed_decimal("-3"), Some(-3));
    assert_eq!(crate::number::signed_decimal("2"), None);
    assert_eq!(crate::number::signed_decimal("+02"), None);
}
