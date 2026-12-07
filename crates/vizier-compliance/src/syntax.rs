//! Magic's compliance document shape on the shared bounded parser.

pub use vizier_compliance_core::syntax::{
    Document, SourceSpan, Statement, SyntaxError, Token, TokenValue,
};

/// Parse a source and validate Magic's required headers and top-level blocks.
///
/// # Errors
/// Returns the first syntax or Magic document-shape error with its source span.
pub fn parse_document(input: &str, source: &str) -> Result<Document, SyntaxError> {
    let document = vizier_compliance_core::syntax::parse_document(input, source)?;
    validate_input(&document.statements)?;
    Ok(document)
}

fn validate_input(statements: &[Statement]) -> Result<(), SyntaxError> {
    let block_index = statements
        .iter()
        .position(|statement| statement.children.is_some())
        .unwrap_or(statements.len());
    let allowed = [
        "compliance",
        "id",
        "case",
        "rules",
        "oracle",
        "defaults",
        "format",
        "seed",
        "tags",
        "covers",
    ];
    let mut fields = Vec::new();
    for statement in &statements[..block_index] {
        let (name, _) = assignment(statement)?;
        if !allowed.contains(&name) {
            return Err(SyntaxError::new(
                &statement.span,
                format!("unknown header field {name:?}"),
            ));
        }
        if fields.contains(&name) {
            return Err(SyntaxError::new(
                &statement.span,
                format!("duplicate header field {name:?}"),
            ));
        }
        fields.push(name);
    }
    for required in ["compliance", "id", "case", "rules", "oracle", "defaults"] {
        if !fields.contains(&required) {
            return Err(SyntaxError::new(
                &first_span(statements),
                format!("missing header field {required:?}"),
            ));
        }
    }
    let blocks = &statements[block_index..];
    let state_index = usize::from(
        blocks
            .first()
            .is_some_and(|value| value.words() == ["definitions"]),
    );
    require_block(blocks.get(state_index), "state", statements)?;
    require_block(blocks.get(state_index + 1), "actions", statements)?;
    if blocks.len() != state_index + 2 {
        return Err(SyntaxError::new(
            &blocks[state_index + 2].span,
            "unexpected top-level statement",
        ));
    }
    Ok(())
}

fn assignment(statement: &Statement) -> Result<(&str, &[Token]), SyntaxError> {
    if statement.children.is_some() || statement.head.len() < 3 {
        return Err(SyntaxError::new(
            &statement.span,
            "header field must use name = value",
        ));
    }
    let TokenValue::Word(name) = &statement.head[0].value else {
        return Err(SyntaxError::new(
            &statement.span,
            "header field must begin with a name",
        ));
    };
    if !matches!(statement.head[1].value, TokenValue::Symbol("=")) {
        return Err(SyntaxError::new(
            &statement.span,
            "header field must use name = value",
        ));
    }
    Ok((name, &statement.head[2..]))
}

fn require_block(
    statement: Option<&Statement>,
    name: &str,
    all: &[Statement],
) -> Result<(), SyntaxError> {
    let Some(statement) = statement else {
        return Err(SyntaxError::new(
            &first_span(all),
            format!("missing {name} block"),
        ));
    };
    if statement.words() != [name] || statement.children.is_none() {
        return Err(SyntaxError::new(
            &statement.span,
            format!("expected {name} block"),
        ));
    }
    Ok(())
}

fn first_span(statements: &[Statement]) -> SourceSpan {
    statements.first().map_or_else(
        || SourceSpan {
            source: "<input>".to_owned(),
            line: 1,
            column: 1,
            offset: 0,
        },
        |statement| statement.span.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::{TokenValue, parse_document};

    const MINIMAL: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/spec/vectors/valid/minimal.mtg"
    ));

    #[test]
    fn shared_minimal_vector_parses() {
        let document = parse_document(MINIMAL, "minimal.mtg").expect("parse");
        assert_eq!(document.statements.len(), 8);
    }

    #[test]
    fn duplicate_header_is_rejected_with_source_location() {
        let source = MINIMAL.replace(
            "id = \"vector.valid.minimal\";",
            "id = \"one\";\nid = \"two\";",
        );
        let error = parse_document(&source, "duplicate.mtg").expect_err("duplicate");
        assert_eq!(error.span.source, "duplicate.mtg");
        assert!(error.reason.contains("duplicate header"));
    }

    #[test]
    fn aliases_and_definitions_are_distinct_tokens() {
        let document = parse_document(
            &MINIMAL.replace("A pass priority", "A cast @spell as $runtime"),
            "tokens.mtg",
        )
        .expect("parse");
        let actions = document.statements.last().expect("actions");
        let action = &actions.children.as_ref().expect("children")[0];
        assert!(matches!(action.head[2].value, TokenValue::Definition(_)));
        assert!(matches!(action.head[4].value, TokenValue::Alias(_)));
    }
}
