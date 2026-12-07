use super::*;

#[test]
fn syntax_is_independent_of_game_headers_and_vocabulary() {
    let document = parse_document(
        "game = example; state { A influence = 30; parts = [@frame, $part]; } actions { A build; }",
        "machine.case",
    )
    .unwrap();
    assert_eq!(document.statements.len(), 3);
    let state = document.statements[1].children.as_ref().unwrap();
    assert_eq!(state[0].head[0].value, TokenValue::Word("A".into()));
    assert!(
        state[1]
            .head
            .iter()
            .any(|token| matches!(token.value, TokenValue::Definition(_)))
    );
    assert!(
        state[1]
            .head
            .iter()
            .any(|token| matches!(token.value, TokenValue::Alias(_)))
    );
}

#[test]
fn lexical_and_structural_errors_retain_source_locations() {
    for source in [
        "value = \"unterminated;",
        "state { value = 1;",
        "value = [1);",
        "value = 1",
        "}",
    ] {
        let error = parse_document(source, "broken.case").unwrap_err();
        assert_eq!(error.span.source, "broken.case");
        assert!(error.span.line >= 1);
        assert!(error.span.column >= 1);
    }
    let document =
        parse_document("# comment\nvalue = \"quoted \\\"word\\\"\";", "quoted.case").unwrap();
    assert_eq!(document.statements[0].span.line, 2);
    assert_eq!(
        document.statements[0].head[2].value,
        TokenValue::String("quoted \"word\"".into())
    );
}

#[test]
fn size_and_nesting_are_bounded_before_game_parsing() {
    let error = parse_document(&" ".repeat(MAXIMUM_INPUT_BYTES + 1), "huge.case").unwrap_err();
    assert_eq!(error.reason, "input exceeds the byte limit");
    let source = format!(
        "{}{}",
        "block {".repeat(MAXIMUM_BLOCK_DEPTH + 2),
        "}".repeat(MAXIMUM_BLOCK_DEPTH + 2)
    );
    assert_eq!(
        parse_document(&source, "deep.case").unwrap_err().reason,
        "block nesting exceeds the limit"
    );
}
