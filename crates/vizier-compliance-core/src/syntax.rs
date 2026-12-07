use std::fmt;

pub const MAXIMUM_INPUT_BYTES: usize = 1024 * 1024;
const MAXIMUM_STATEMENTS: usize = 100_000;
const MAXIMUM_BLOCK_DEPTH: usize = 64;
const MAXIMUM_LIST_ITEMS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    pub source: String,
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}

impl fmt::Display for SourceSpan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}:{}", self.source, self.line, self.column)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenValue {
    Word(String),
    String(String),
    Integer(i64),
    Alias(String),
    Definition(String),
    Symbol(&'static str),
    End,
}

impl TokenValue {
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Word(value)
            | Self::String(value)
            | Self::Alias(value)
            | Self::Definition(value) => Some(value),
            Self::Symbol(value) => Some(value),
            Self::Integer(_) | Self::End => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub value: TokenValue,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub head: Vec<Token>,
    pub children: Option<Vec<Self>>,
    pub span: SourceSpan,
}

impl Statement {
    #[must_use]
    pub fn words(&self) -> Vec<&str> {
        self.head
            .iter()
            .filter_map(|token| token.value.text())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    pub span: SourceSpan,
    pub reason: String,
}

impl SyntaxError {
    #[must_use]
    pub fn new(span: &SourceSpan, reason: impl Into<String>) -> Self {
        Self {
            span: span.clone(),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.span, self.reason)
    }
}

impl std::error::Error for SyntaxError {}

/// Parses one bounded compliance source document.
///
/// # Errors
///
/// Returns the first lexical or structural error with a
/// source location.
pub fn parse_document(input: &str, source: &str) -> Result<Document, SyntaxError> {
    // A version 4 template runs standalone as its version 3 expansion with the defaults (`template`).
    let expanded;
    let input = if crate::template::is_template(input) {
        expanded = crate::template::expand_input(input, None).map_err(|error| SyntaxError {
            span: SourceSpan {
                source: source.to_owned(),
                line: 1,
                column: 1,
                offset: 0,
            },
            reason: format!("template: {error}"),
        })?;
        expanded.as_str()
    } else {
        input
    };
    let tokens = lex(input, source)?;
    let mut parser = Parser::new(tokens);
    let statements = parser.parse_statements(0, false)?;
    Ok(Document { statements })
}

fn lex(input: &str, source: &str) -> Result<Vec<Token>, SyntaxError> {
    if input.len() > MAXIMUM_INPUT_BYTES {
        return Err(SyntaxError {
            span: SourceSpan {
                source: source.to_owned(),
                line: 1,
                column: 1,
                offset: 0,
            },
            reason: "input exceeds the byte limit".to_owned(),
        });
    }
    let mut lexer = Lexer::new(input, source);
    let mut tokens = Vec::new();
    while let Some(token) = lexer.next_token()? {
        tokens.push(token);
    }
    tokens.push(Token {
        value: TokenValue::End,
        span: lexer.span(),
    });
    Ok(tokens)
}

struct Lexer<'a> {
    input: &'a str,
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    const fn new(input: &'a str, source: &'a str) -> Self {
        Self {
            input,
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn span(&self) -> SourceSpan {
        SourceSpan {
            source: self.source.to_owned(),
            line: self.line,
            column: self.column,
            offset: self.offset,
        }
    }

    fn next_token(&mut self) -> Result<Option<Token>, SyntaxError> {
        self.skip_trivia();
        if self.offset == self.input.len() {
            return Ok(None);
        }
        let span = self.span();
        let Some(character) = self.peek() else {
            return Ok(None);
        };
        let value = if character == '"' {
            TokenValue::String(self.read_string(&span)?)
        } else if matches!(character, '$' | '@') {
            self.read_prefixed(character, &span)?
        } else if character.is_ascii_alphabetic() || character == '_' {
            TokenValue::Word(self.read_identifier())
        } else if character.is_ascii_digit() || self.starts_signed_integer() {
            TokenValue::Integer(self.read_integer(&span)?)
        } else if let Some(operator) = self.read_operator() {
            TokenValue::Symbol(operator)
        } else if "{}[](),;=:.+-".contains(character) {
            self.advance();
            TokenValue::Symbol(symbol_for(character))
        } else {
            return Err(SyntaxError::new(
                &span,
                format!("unexpected character {character:?}"),
            ));
        };
        Ok(Some(Token { value, span }))
    }

    fn skip_trivia(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.advance();
            }
            if self.peek() != Some('#') {
                return;
            }
            while self.peek().is_some_and(|value| value != '\n') {
                self.advance();
            }
        }
    }

    fn read_string(&mut self, span: &SourceSpan) -> Result<String, SyntaxError> {
        let start = self.offset;
        self.advance();
        let mut escaped = false;
        loop {
            let Some(character) = self.peek() else {
                return Err(SyntaxError::new(span, "unterminated string literal"));
            };
            if character == '\n' && !escaped {
                return Err(SyntaxError::new(
                    span,
                    "string literal contains an unescaped newline",
                ));
            }
            self.advance();
            if character == '"' && !escaped {
                break;
            }
            escaped = character == '\\' && !escaped;
            if character != '\\' {
                escaped = false;
            }
        }
        serde_json::from_str(&self.input[start..self.offset])
            .map_err(|error| SyntaxError::new(span, format!("invalid string escape: {error}")))
    }

    fn read_prefixed(
        &mut self,
        prefix: char,
        span: &SourceSpan,
    ) -> Result<TokenValue, SyntaxError> {
        self.advance();
        if !self
            .peek()
            .is_some_and(|value| value.is_ascii_alphabetic() || value == '_')
        {
            return Err(SyntaxError::new(
                span,
                format!("{prefix} must prefix an identifier"),
            ));
        }
        let value = self.read_identifier();
        Ok(if prefix == '$' {
            TokenValue::Alias(value)
        } else {
            TokenValue::Definition(value)
        })
    }

    fn read_identifier(&mut self) -> String {
        let start = self.offset;
        while self
            .peek()
            .is_some_and(|value| value.is_ascii_alphanumeric() || value == '_')
        {
            self.advance();
        }
        self.input[start..self.offset].to_owned()
    }

    fn read_integer(&mut self, span: &SourceSpan) -> Result<i64, SyntaxError> {
        let start = self.offset;
        if self.peek() == Some('-') {
            self.advance();
        }
        while self.peek().is_some_and(|value| value.is_ascii_digit()) {
            self.advance();
        }
        self.input[start..self.offset]
            .parse()
            .map_err(|error| SyntaxError::new(span, format!("invalid integer: {error}")))
    }

    fn read_operator(&mut self) -> Option<&'static str> {
        for operator in ["->", "+=", "==", "!="] {
            if self.input[self.offset..].starts_with(operator) {
                for _ in operator.chars() {
                    self.advance();
                }
                return Some(operator);
            }
        }
        None
    }

    fn starts_signed_integer(&self) -> bool {
        self.peek() == Some('-')
            && self.input[self.offset + 1..]
                .chars()
                .next()
                .is_some_and(|value| value.is_ascii_digit())
    }

    fn peek(&self) -> Option<char> {
        self.input[self.offset..].chars().next()
    }

    fn advance(&mut self) {
        let Some(character) = self.peek() else {
            return;
        };
        self.offset += character.len_utf8();
        if character == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
    }
}

const fn symbol_for(character: char) -> &'static str {
    match character {
        '{' => "{",
        '}' => "}",
        '[' => "[",
        ']' => "]",
        '(' => "(",
        ')' => ")",
        ',' => ",",
        ';' => ";",
        '=' => "=",
        ':' => ":",
        '.' => ".",
        '+' => "+",
        '-' => "-",
        _ => unreachable!(),
    }
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
    statement_count: usize,
    list_item_count: usize,
}

impl Parser {
    const fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            index: 0,
            statement_count: 0,
            list_item_count: 0,
        }
    }

    fn parse_statements(
        &mut self,
        depth: usize,
        stop_at_brace: bool,
    ) -> Result<Vec<Statement>, SyntaxError> {
        if depth > MAXIMUM_BLOCK_DEPTH {
            return Err(SyntaxError::new(
                &self.current().span,
                "block nesting exceeds the limit",
            ));
        }
        let mut statements = Vec::new();
        while !matches!(self.current().value, TokenValue::End) {
            if self.is_symbol("}") {
                if stop_at_brace {
                    self.index += 1;
                    return Ok(statements);
                }
                return Err(SyntaxError::new(
                    &self.current().span,
                    "unmatched closing brace",
                ));
            }
            statements.push(self.parse_statement(depth)?);
            self.statement_count += 1;
            if self.statement_count > MAXIMUM_STATEMENTS {
                return Err(SyntaxError::new(
                    &self.current().span,
                    "statement count exceeds the limit",
                ));
            }
        }
        if stop_at_brace {
            return Err(SyntaxError::new(&self.current().span, "unterminated block"));
        }
        Ok(statements)
    }

    fn parse_statement(&mut self, depth: usize) -> Result<Statement, SyntaxError> {
        let span = self.current().span.clone();
        let mut head = Vec::new();
        let mut square_depth = 0_usize;
        let mut tuple_depth = 0_usize;
        let mut map_depth = 0_usize;
        loop {
            if matches!(self.current().value, TokenValue::End) {
                return Err(SyntaxError::new(
                    &self.current().span,
                    "statement requires a semicolon or block",
                ));
            }
            if self.is_symbol(";") && square_depth == 0 && tuple_depth == 0 && map_depth == 0 {
                let terminator_span = self.current().span.clone();
                self.index += 1;
                if head.is_empty() {
                    return Err(SyntaxError::new(&terminator_span, "empty statement"));
                }
                return Ok(Statement {
                    head,
                    children: None,
                    span,
                });
            }
            if self.is_symbol("{") && square_depth == 0 && tuple_depth == 0 && map_depth == 0 {
                if head.last().is_some_and(|value: &Token| {
                    matches!(value.value, TokenValue::Symbol("=" | "+="))
                }) {
                    map_depth = 1;
                    head.push(self.take());
                    continue;
                }
                if head.is_empty() {
                    return Err(SyntaxError::new(
                        &self.current().span,
                        "block requires a statement head",
                    ));
                }
                self.index += 1;
                let children = self.parse_statements(depth + 1, true)?;
                if self.is_symbol(";") {
                    self.index += 1;
                }
                return Ok(Statement {
                    head,
                    children: Some(children),
                    span,
                });
            }
            self.update_delimiters(&mut square_depth, &mut tuple_depth, &mut map_depth)?;
            head.push(self.take());
        }
    }

    fn update_delimiters(
        &mut self,
        square_depth: &mut usize,
        tuple_depth: &mut usize,
        map_depth: &mut usize,
    ) -> Result<(), SyntaxError> {
        let span = self.current().span.clone();
        match self.current().value {
            TokenValue::Symbol("[") => {
                *square_depth += 1;
                self.list_item_count += 1;
            }
            TokenValue::Symbol(",") if *square_depth > 0 => self.list_item_count += 1,
            TokenValue::Symbol("]") => {
                *square_depth = square_depth
                    .checked_sub(1)
                    .ok_or_else(|| SyntaxError::new(&span, "unmatched closing bracket"))?;
            }
            TokenValue::Symbol("(") => *tuple_depth += 1,
            TokenValue::Symbol(")") => {
                *tuple_depth = tuple_depth
                    .checked_sub(1)
                    .ok_or_else(|| SyntaxError::new(&span, "unmatched closing parenthesis"))?;
            }
            TokenValue::Symbol("{") if *map_depth > 0 => *map_depth += 1,
            TokenValue::Symbol("}") if *map_depth > 0 => *map_depth -= 1,
            TokenValue::Symbol("}") if *square_depth == 0 && *tuple_depth == 0 => {
                return Err(SyntaxError::new(&span, "statement requires a semicolon"));
            }
            _ => {}
        }
        if self.list_item_count > MAXIMUM_LIST_ITEMS {
            return Err(SyntaxError::new(&span, "list item count exceeds the limit"));
        }
        Ok(())
    }

    fn current(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn take(&mut self) -> Token {
        let token = self.tokens[self.index].clone();
        self.index += 1;
        token
    }

    fn is_symbol(&self, symbol: &str) -> bool {
        matches!(&self.current().value, TokenValue::Symbol(value) if *value == symbol)
    }
}

#[cfg(test)]
#[path = "syntax_tests.rs"]
mod tests;
