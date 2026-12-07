use super::*;
#[derive(Debug, PartialEq, Eq)]
enum Atom {
    Text(String),
    Symbol(u8),
}
impl TextToken for Atom {
    fn from_text(value: String) -> Self {
        Self::Text(value)
    }
    fn text_mut(&mut self) -> Option<&mut String> {
        if let Self::Text(value) = self {
            Some(value)
        } else {
            None
        }
    }
    fn into_text(self) -> Result<String, Self> {
        if let Self::Text(value) = self {
            Ok(value)
        } else {
            Err(self)
        }
    }
}
#[test]
fn builder_merges_text_without_erasing_symbols() {
    let mut b = TokenBuilder::<Atom>::default();
    assert!(b.is_empty());
    b.text("");
    assert!(b.is_empty());
    b.text("Pay ");
    b.text("one ");
    b.token(Atom::Symbol(3));
    b.extend([
        Atom::Text(" then ".into()),
        Atom::Text("draw".into()),
        Atom::Symbol(9),
    ]);
    assert_eq!(
        b.finish(),
        vec![
            Atom::Text("Pay one ".into()),
            Atom::Symbol(3),
            Atom::Text(" then draw".into()),
            Atom::Symbol(9)
        ]
    );
}
#[test]
fn reminders_preserve_utf8_offsets_and_reject_unbalanced_input() {
    let input = "Ω (outer (雪) reminder) keep.";
    let output = strip_reminders(input).unwrap();
    assert_eq!(input.len(), output.len());
    assert_eq!(output.find("keep"), input.find("keep"));
    assert!(!output.contains('雪'));
    let error = strip_reminders("é)").unwrap_err();
    assert_eq!((error.start, error.end), (2, 3));
    let error = strip_reminders("é(foo").unwrap_err();
    assert_eq!((error.start, error.end), (2, 6));
}
#[test]
fn cursor_leaves_failed_match_untouched_and_consumes_delimiters() {
    let mut c = ClauseCursor::new("Pay 雪: draw.");
    assert!(!c.take("pay"));
    assert_eq!(c.remaining(), "Pay 雪: draw.");
    assert!(c.take("Pay "));
    assert_eq!(c.take_until(": "), Some("雪"));
    assert_eq!(c.take_remaining(), "draw.");
    assert!(c.is_finished());
}
fn header_and_body_join_preserves_ranges_and_stops_before_another_clause() {
    let rules = [JoinRule {
        heads: &[LinePattern::Exact("Prefix")],
        continuation: Continuation::NextThenWhile(
            LinePattern::Exact("Header"),
            LinePattern::Prefix("+ "),
        ),
    }];
    let text = "Prefix\nHeader\n+ first\n+ second\nOther";
    assert_eq!(
        source_clauses(text, &rules),
        vec![(0, "Prefix\nHeader\n+ first\n+ second"), (31, "Other")]
    );
    assert_eq!(source_clauses("Prefix\nWrong\n+ first", &rules).len(), 3);
}
#[test]
fn segmentation_preserves_original_ranges_with_game_owned_joins() {
    header_and_body_join_preserves_ranges_and_stops_before_another_clause();
    let text = "  Choose one —\r\n\n • first\r\n • second\n\n  Other.\n";
    let rules = [JoinRule {
        heads: &[LinePattern::Suffix("Choose one —")],
        continuation: Continuation::While(LinePattern::Prefix("• ")),
    }];
    let clauses = source_clauses(text, &rules);
    assert_eq!(clauses.len(), 2);
    assert_eq!(clauses[0].0, 2);
    assert_eq!(clauses[0].1, "Choose one —\r\n\n • first\r\n • second");
    for (offset, clause) in clauses {
        assert_eq!(&text[offset..offset + clause.len()], clause);
    }
    assert_eq!(source_clauses(text, &[]).len(), 4);
}
#[test]
fn single_following_joins_do_not_consume_a_wrong_tail() {
    let rules = [JoinRule {
        heads: &[LinePattern::Exact("Counter.")],
        continuation: Continuation::Next(LinePattern::Prefix("Amass ")),
    }];
    assert_eq!(source_clauses("Counter.\nDraw.\nAmass 2.", &rules).len(), 3);
    assert_eq!(
        source_clauses("Counter.\nAmass 2.\nDraw.", &rules)[0].1,
        "Counter.\nAmass 2."
    );
    assert_eq!(source_clauses("Counter.", &rules).len(), 1);
    assert!(source_clauses(" \n\r\n", &rules).is_empty());
}

#[test]
fn repeated_lines_can_have_one_optional_suffix() {
    let rules = [JoinRule {
        heads: &[LinePattern::Exact("Choose:")],
        continuation: Continuation::WhileThenOptional(
            LinePattern::Prefix("• "),
            LinePattern::Prefix("Additional "),
        ),
    }];
    for (text, first, count) in [
        (
            "Choose:\n• A\n• B\nAdditional cost\nNext",
            "Choose:\n• A\n• B\nAdditional cost",
            2,
        ),
        ("Choose:\n• A\nNext", "Choose:\n• A", 2),
        ("Choose:\nAdditional cost", "Choose:", 2),
        (
            "Choose:\n• A\nAdditional cost\nAdditional second",
            "Choose:\n• A\nAdditional cost",
            2,
        ),
    ] {
        let clauses = source_clauses(text, &rules);
        assert_eq!(clauses[0].1, first);
        assert_eq!(clauses.len(), count);
        for (offset, clause) in clauses {
            assert_eq!(&text[offset..offset + clause.len()], clause);
        }
    }
}

#[test]
fn prefix_containing_joins_only_the_qualified_following_line() {
    let rules = [JoinRule {
        heads: &[LinePattern::Any],
        continuation: Continuation::Next(LinePattern::PrefixContaining(
            "Ferocious — ",
            " instead if ",
        )),
    }];
    let text = "  First.\n  Ferocious — Other instead if true.\nLast.";
    let clauses = source_clauses(text, &rules);
    assert_eq!(
        clauses,
        vec![
            (2, "First.\n  Ferocious — Other instead if true."),
            (48, "Last.")
        ]
    );
    for next in ["Ferocious — Other.", "Other instead if true."] {
        assert_eq!(source_clauses(&format!("First.\n{next}"), &rules).len(), 2);
    }
}
