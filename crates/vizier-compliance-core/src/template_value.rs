//! Typed template values (see `template`): a parameter's type is its default's kind, a placeholder renders the
//! value's canonical spelling, and a binding is carried as that spelling (an integer stays an integer).

use std::fmt::Write as _;

use super::TemplateError;

/// The spelling of a binding whose card lacks the fact: the line of its `%{name?}` placeholder is omitted.
pub const ABSENT_SPELLING: &str = "none";

/// One item of a list value: a bare word or a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Word(String),
    Text(String),
}

/// A typed parameter value rendered in the case grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
    Word(String),
    Text(String),
    Items(Vec<Item>),
    Counts(Vec<(String, i64)>),
}

impl Value {
    /// `integer`, `word`, `string`, `list` or `map`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Integer(_) => "integer",
            Value::Word(_) => "word",
            Value::Text(_) => "string",
            Value::Items(_) => "list",
            Value::Counts(_) => "map",
        }
    }

    /// The canonical spelling, which is also how the value's placeholder expands.
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Value::Integer(value) => value.to_string(),
            Value::Word(word) => word.clone(),
            Value::Text(text) => json_string(text),
            Value::Items(items) => {
                let rendered: Vec<_> = items
                    .iter()
                    .map(|item| match item {
                        Item::Word(word) => word.clone(),
                        Item::Text(text) => json_string(text),
                    })
                    .collect();
                format!("[{}]", rendered.join(", "))
            }
            Value::Counts(entries) if entries.is_empty() => "{}".to_owned(),
            Value::Counts(entries) => {
                let rendered: Vec<_> = entries
                    .iter()
                    .map(|(name, count)| format!("{name}: {count}"))
                    .collect();
                format!("{{ {} }}", rendered.join(", "))
            }
        }
    }
}

/// The JSON spelling of a string, as Python's `json.dumps` writes it (non-ASCII escaped).
#[must_use]
pub fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for char in value.chars() {
        match char {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            c => {
                let mut buffer = [0u16; 2];
                for unit in c.encode_utf16(&mut buffer) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out.push('"');
    out
}

fn is_word(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|next| next.is_ascii_alphanumeric() || next == '_')
}

fn is_integer(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// The tokens of a list or map body: strings, words, integers and the punctuation `,` and `:`.
fn tokens(inner: &str) -> Result<Vec<String>, TemplateError> {
    let bytes = inner.as_bytes();
    let (mut found, mut index) = (Vec::new(), 0);
    while index < bytes.len() {
        let char = bytes[index];
        if char.is_ascii_whitespace() {
            index += 1;
        } else if char == b'"' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            if end >= bytes.len() {
                return Err(TemplateError::new(format!(
                    "unterminated string in {inner:?}"
                )));
            }
            found.push(inner[index..=end].to_owned());
            index = end + 1;
        } else if char.is_ascii_alphabetic()
            || char == b'_'
            || char == b'-'
            || char.is_ascii_digit()
        {
            let mut end = index + 1;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            found.push(inner[index..end].to_owned());
            index = end;
        } else {
            let width = inner[index..].chars().next().map_or(1, char::len_utf8);
            found.push(inner[index..index + width].to_owned());
            index += width;
        }
    }
    Ok(found)
}

fn items(inner: &str) -> Result<Value, TemplateError> {
    let mut values = Vec::new();
    let mut expect_item = true;
    for token in tokens(inner)? {
        if expect_item {
            if token.starts_with('"') {
                let text: String = serde_json::from_str(&token).map_err(|_| {
                    TemplateError::new(format!("list item is not a string: {token:?}"))
                })?;
                values.push(Item::Text(text));
            } else if is_word(&token) {
                values.push(Item::Word(token));
            } else {
                return Err(TemplateError::new(format!(
                    "list item is not a word or a string: {token:?}"
                )));
            }
        } else if token != "," {
            return Err(TemplateError::new(format!(
                "list items are separated by commas: {inner:?}"
            )));
        }
        expect_item = !expect_item;
    }
    if !values.is_empty() && expect_item {
        return Err(TemplateError::new(format!(
            "list ends with a separator: {inner:?}"
        )));
    }
    Ok(Value::Items(values))
}

fn counts(inner: &str) -> Result<Value, TemplateError> {
    let found = tokens(inner)?;
    let mut rest = found.as_slice();
    let mut entries: Vec<(String, i64)> = Vec::new();
    while !rest.is_empty() {
        let [name, colon, count, ..] = rest else {
            return Err(TemplateError::new(format!(
                "map entries are `word: integer`: {inner:?}"
            )));
        };
        let count: i64 = match (is_word(name), colon.as_str(), is_integer(count)) {
            (true, ":", true) => count.parse().map_err(|_| {
                TemplateError::new(format!("map entries are `word: integer`: {inner:?}"))
            })?,
            _ => {
                return Err(TemplateError::new(format!(
                    "map entries are `word: integer`: {inner:?}"
                )));
            }
        };
        if entries.iter().any(|(seen, _)| seen == name) {
            return Err(TemplateError::new(format!("map names {name:?} twice")));
        }
        entries.push((name.clone(), count));
        rest = &rest[3..];
        if let Some((separator, after)) = rest.split_first() {
            if separator != "," || after.is_empty() {
                return Err(TemplateError::new(format!(
                    "map entries are separated by commas: {inner:?}"
                )));
            }
            rest = after;
        }
    }
    Ok(Value::Counts(entries))
}

/// The value a spelling denotes. Only bindings can use `none`.
///
/// # Errors
/// Refuses `none` and any other spelling.
pub fn parse_value(spelling: &str) -> Result<Value, TemplateError> {
    let text = spelling.trim();
    if is_integer(text) {
        return text
            .parse()
            .map(Value::Integer)
            .map_err(|_| TemplateError::new(format!("integer out of range: {text:?}")));
    }
    if text == ABSENT_SPELLING {
        return Err(TemplateError::new(
            "none is not a value; only a binding may be none",
        ));
    }
    if is_word(text) {
        return Ok(Value::Word(text.to_owned()));
    }
    if text.starts_with('"') {
        return serde_json::from_str(text)
            .map(Value::Text)
            .map_err(|_| TemplateError::new(format!("invalid string: {text:?}")));
    }
    if let Some(inner) = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return items(inner);
    }
    if let Some(inner) = text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    {
        return counts(inner);
    }
    Err(TemplateError::new(format!(
        "value is not an integer, a word, a string, a list or a map: {spelling:?}"
    )))
}

/// A binding as a record or manifest carries it: a value's spelling, or `none` (`Ok(None)`) for an absent fact.
///
/// # Errors
/// Refuses a spelling that denotes no value.
pub fn parse_binding(spelling: &str) -> Result<Option<Value>, TemplateError> {
    if spelling.trim() == ABSENT_SPELLING {
        return Ok(None);
    }
    parse_value(spelling).map(Some)
}
