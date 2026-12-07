//! Compliance templates: a `compliance = 4` case declares a subject and typed parameters, and expands to an
//! ordinary `compliance = 3` case, standalone with its defaults or as an instance with a real card and
//! bindings.
//!
//! A parameter's type is its default's: an integer (`bonus = 1`), a word (`color = green`), a list of words or
//! strings (`colors = [white, blue]`, `supertypes = ["Legendary"]`), a quoted string or an ordered kind-to-count map
//! (`pool = { white: 1, colorless: 2 }`). A placeholder `%{name}` renders the value; integer placeholders may
//! also be sums and differences (`%{2 + bonus}`). A binding is written as the value's spelling (an integer
//! stays an integer), or `none` when the card lacks the fact; a line whose `%{name?}` placeholder is bound
//! `none` is omitted from the expansion, and `none` anywhere else is invalid.
//!
//! Expansion is text in, text out over strings, comments, braces, words and `%{...}` placeholders, so the
//! version 3 lexer, parser and adapters never see version 4 syntax. The runner's `template.py` implements the
//! same rules against the same vectors (`compliance/spec/vectors/templates`); see
//! design/compliance-templates.md.

use std::collections::BTreeMap;
use std::fmt;

const VERSION: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError(String);

impl TemplateError {
    fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}

impl fmt::Display for TemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for TemplateError {}

/// A template's subject definition and its parameters with their typed defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub subject: String,
    pub default_card: Option<String>,
    pub parameters: BTreeMap<String, Value>,
}

/// A real card in a template's subject place, with the case identity and bindings it runs under. A binding is
/// the spelling a record or manifest carries: an integer's digits, a value's spelling or `none`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub case_id: String,
    pub card: String,
    pub tags: Vec<String>,
    pub bindings: BTreeMap<String, String>,
}

/// The values an expansion renders: each parameter's default or binding, `None` for a binding of `none`.
pub type Values = BTreeMap<String, Option<Value>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    String,
    Comment,
    Placeholder,
    Open,
    Close,
    Word,
    Other,
}

/// `(kind, start, end)` byte ranges over the text.
fn scan(text: &str) -> Result<Vec<(Kind, usize, usize)>, TemplateError> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let char = bytes[index];
        let (kind, end) = if char == b'"' {
            let mut end = index + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            (Kind::String, (end + 1).min(bytes.len()))
        } else if char == b'#' {
            (
                Kind::Comment,
                text[index..]
                    .find('\n')
                    .map_or(bytes.len(), |end| index + end),
            )
        } else if text[index..].starts_with("%{") {
            let end = text[index..]
                .find('}')
                .map(|end| index + end)
                .filter(|end| !text[index..*end].contains('\n'))
                .ok_or_else(|| TemplateError::new("unterminated placeholder"))?;
            (Kind::Placeholder, end + 1)
        } else if char == b'{' {
            (Kind::Open, index + 1)
        } else if char == b'}' {
            (Kind::Close, index + 1)
        } else if char.is_ascii_alphabetic() || matches!(char, b'_' | b'@' | b'$') {
            let mut end = index + 1;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }
            (Kind::Word, end)
        } else {
            let width = text[index..].chars().next().map_or(1, char::len_utf8);
            (Kind::Other, index + width)
        };
        found.push((kind, index, end));
        index = end;
    }
    Ok(found)
}

/// Top-level blocks: `(name, start of the name, open brace, end after the closing brace)`.
fn blocks(text: &str) -> Result<Vec<(String, usize, usize, usize)>, TemplateError> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut last_word: Option<(String, usize)> = None;
    let mut opened: Option<(Option<(String, usize)>, usize)> = None;
    for (kind, start, end) in scan(text)? {
        match kind {
            Kind::Word if depth == 0 => last_word = Some((text[start..end].to_owned(), start)),
            Kind::Open => {
                if depth == 0 {
                    opened = Some((last_word.clone(), start));
                }
                depth += 1;
            }
            Kind::Close => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| TemplateError::new("unbalanced braces"))?;
                if depth == 0
                    && let Some((Some((name, name_start)), brace)) = opened.take()
                {
                    found.push((name, name_start, brace, end));
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(TemplateError::new("unbalanced braces"));
    }
    Ok(found)
}

/// `;`-terminated statements and `name { ... }` blocks of one block body, comments blanked.
fn statements(body: &str) -> Result<Vec<String>, TemplateError> {
    let mut blanked = String::with_capacity(body.len());
    for (kind, start, end) in scan(body)? {
        if kind == Kind::Comment {
            blanked.extend(std::iter::repeat_n(' ', end - start));
        } else {
            blanked.push_str(&body[start..end]);
        }
    }
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (kind, at, end) in scan(&blanked)? {
        match kind {
            Kind::Open => depth += 1,
            Kind::Close => {
                depth -= 1;
                if depth == 0 {
                    parts.push(blanked[start..end].trim().to_owned());
                    start = end;
                }
            }
            Kind::Other if &blanked[at..end] == ";" && depth == 0 => {
                parts.push(blanked[start..at].trim().to_owned());
                start = end;
            }
            _ => {}
        }
    }
    let rest = blanked[start..].trim();
    if !rest.is_empty() {
        return Err(TemplateError::new(format!(
            "unterminated template statement {rest:?}"
        )));
    }
    Ok(parts.into_iter().filter(|part| !part.is_empty()).collect())
}

fn header_version(text: &str) -> Option<u32> {
    text.lines().find_map(|line| {
        let rest = line
            .strip_prefix("compliance")?
            .trim_start()
            .strip_prefix('=')?;
        rest.trim().strip_suffix(';')?.trim().parse().ok()
    })
}

/// Whether the text is a version 4 template case.
#[must_use]
pub fn is_template(text: &str) -> bool {
    header_version(text) == Some(VERSION)
}

fn is_name(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first == '_')
        && chars.all(|next| next.is_ascii_lowercase() || next.is_ascii_digit() || next == '_')
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|next| next.is_ascii_alphanumeric() || next == '_')
}

fn parameters(statement: &str, into: &mut BTreeMap<String, Value>) -> Result<(), TemplateError> {
    let body = statement["parameters".len()..].trim();
    let inner = body
        .strip_prefix('{')
        .and_then(|body| body.strip_suffix('}'))
        .ok_or_else(|| TemplateError::new("parameters must be a block"))?;
    for item in statements(inner)? {
        let Some((name, spelling)) = item
            .split_once('=')
            .map(|(name, spelling)| (name.trim(), spelling))
            .filter(|(name, _)| is_name(name) && !into.contains_key(*name))
        else {
            return Err(TemplateError::new(format!(
                "parameter must be a new name = value: {item:?}"
            )));
        };
        let value = parse_value(spelling)
            .map_err(|error| TemplateError::new(format!("parameter {name}: {error}")))?;
        into.insert(name.to_owned(), value);
    }
    Ok(())
}

/// The template block of a version 4 case.
///
/// # Errors
/// Refuses a case without exactly one well-formed template block naming one subject.
pub fn parse(text: &str) -> Result<Template, TemplateError> {
    let found: Vec<_> = blocks(text)?
        .into_iter()
        .filter(|block| block.0 == "template")
        .collect();
    let [(_, _, brace, end)] = found.as_slice() else {
        return Err(TemplateError::new(
            "a compliance = 4 case declares exactly one template block",
        ));
    };
    let mut subject = None;
    let mut default_card = None;
    let mut parameters_found = BTreeMap::new();
    for statement in statements(&text[brace + 1..end - 1])? {
        if let Some(rest) = statement
            .strip_prefix("subject")
            .filter(|rest| rest.starts_with(char::is_whitespace))
        {
            if subject.is_some() {
                return Err(TemplateError::new("a template names one subject"));
            }
            let rest = rest.trim_start();
            let (alias, suffix) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let name = alias
                .strip_prefix('@')
                .filter(|name| is_identifier(name))
                .ok_or_else(|| TemplateError::new("a template subject needs a definition alias"))?;
            subject = Some(name.to_owned());
            if !suffix.trim().is_empty() {
                let card = suffix
                    .trim_start()
                    .strip_prefix("from")
                    .filter(|card| card.starts_with(char::is_whitespace))
                    .ok_or_else(|| {
                        TemplateError::new(
                            "a template subject default takes `from` and a quoted card name",
                        )
                    })?;
                let Value::Text(card) = parse_value(card)? else {
                    return Err(TemplateError::new(
                        "a template subject default needs a quoted card name",
                    ));
                };
                if card.trim().is_empty() {
                    return Err(TemplateError::new(
                        "a template subject default needs a card name",
                    ));
                }
                default_card = Some(card);
            }
        } else if statement.starts_with("parameters") && statement.ends_with('}') {
            parameters(&statement, &mut parameters_found)?;
        } else {
            return Err(TemplateError::new(format!(
                "unknown template statement {statement:?}"
            )));
        }
    }
    let subject = subject.ok_or_else(|| TemplateError::new("a template names its subject"))?;
    Ok(Template {
        subject,
        default_card,
        parameters: parameters_found,
    })
}

/// `name`, `integer`, or a sum and difference of them; nothing else. Every named parameter must be an integer.
///
/// # Errors
/// Refuses any other expression, any name without a value, an absent name and a typed name.
pub fn evaluate(expression: &str, values: &Values) -> Result<i64, TemplateError> {
    let invalid = || {
        TemplateError::new(format!(
            "placeholder is not integer arithmetic over names: {expression:?}"
        ))
    };
    let compact: String = expression
        .chars()
        .filter(|char| !char.is_whitespace())
        .collect();
    let (mut total, mut sign, mut rest) = (0i64, 1i64, compact.as_str());
    let mut expect_term = true;
    while !rest.is_empty() {
        if expect_term {
            let negative =
                rest.starts_with('-') && rest[1..].starts_with(|c: char| c.is_ascii_digit());
            let length = rest[usize::from(negative)..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .map_or(rest.len(), |end| end + usize::from(negative));
            let term = &rest[..length];
            let value = if let Ok(number) = term.parse::<i64>() {
                number
            } else if is_name(term) {
                match values.get(term) {
                    None => {
                        return Err(TemplateError::new(format!(
                            "placeholder names an undeclared parameter {term:?}"
                        )));
                    }
                    Some(None) => {
                        return Err(TemplateError::new(format!(
                            "placeholder uses the absent parameter {term:?} outside %{{{term}?}}"
                        )));
                    }
                    Some(Some(Value::Integer(number))) => *number,
                    Some(Some(other)) => {
                        return Err(TemplateError::new(format!(
                            "placeholder arithmetic needs integers; {term:?} is a {}",
                            other.kind()
                        )));
                    }
                }
            } else {
                return Err(invalid());
            };
            total = total.checked_add(sign * value).ok_or_else(invalid)?;
            rest = &rest[length..];
        } else {
            sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return Err(invalid()),
            };
            rest = &rest[1..];
        }
        expect_term = !expect_term;
    }
    if expect_term {
        return Err(invalid());
    }
    Ok(total)
}

/// What `%{expression}` expands to: a value's spelling or an integer sum; `None` for a `%{name?}` whose
/// parameter is absent, which omits the line.
///
/// # Errors
/// Refuses an ill-formed placeholder, an undeclared name, an absent name outside `%{name?}` and an optional
/// marker on anything but a name.
pub fn placeholder(expression: &str, values: &Values) -> Result<Option<String>, TemplateError> {
    let compact: String = expression
        .chars()
        .filter(|char| !char.is_whitespace())
        .collect();
    let optional = compact.ends_with('?');
    let name = compact.strip_suffix('?').unwrap_or(&compact);
    if is_name(name) && (optional || values.contains_key(name)) {
        return match values.get(name) {
            None => Err(TemplateError::new(format!(
                "placeholder names an undeclared parameter {name:?}"
            ))),
            Some(None) if optional => Ok(None),
            Some(None) => Err(TemplateError::new(format!(
                "placeholder uses the absent parameter {name:?} outside %{{{name}?}}"
            ))),
            Some(Some(value)) => Ok(Some(value.render())),
        };
    }
    if optional {
        return Err(TemplateError::new(format!(
            "only a parameter name may be optional: {expression:?}"
        )));
    }
    evaluate(expression, values).map(|total| Some(total.to_string()))
}

/// The text with every placeholder expanded; a line whose optional placeholder is absent is omitted.
///
/// # Errors
/// Refuses an ill-formed placeholder or one naming an undeclared parameter.
pub fn substitute(text: &str, values: &Values) -> Result<String, TemplateError> {
    let mut found = Vec::new();
    for (kind, start, end) in scan(text)? {
        if kind == Kind::Placeholder {
            found.push((start, end, placeholder(&text[start + 2..end - 1], values)?));
        }
    }
    let omitted: Vec<(usize, usize)> = found
        .iter()
        .filter(|(_, _, rendered)| rendered.is_none())
        .map(|(start, end, _)| {
            let line_start = text[..*start].rfind('\n').map_or(0, |index| index + 1);
            let line_end = text[*end..]
                .find('\n')
                .map_or(text.len(), |index| end + index + 1);
            (line_start, line_end)
        })
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end, rendered) in found {
        if let Some((line_start, line_end)) = omitted
            .iter()
            .copied()
            .find(|(line_start, line_end)| *line_start <= start && start < *line_end)
        {
            if line_start >= last {
                out.push_str(&text[last..line_start]);
                last = line_end;
            }
            continue;
        }
        out.push_str(&text[last..start]);
        out.push_str(&rendered.unwrap_or_default());
        last = end;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

/// The parameter values an expansion renders: the defaults, with the instance's bindings parsed and typed.
fn values(template: &Template, instance: Option<&Instance>) -> Result<Values, TemplateError> {
    let mut values: Values = template
        .parameters
        .iter()
        .map(|(name, value)| (name.clone(), Some(value.clone())))
        .collect();
    for (name, spelling) in instance
        .map(|instance| &instance.bindings)
        .into_iter()
        .flatten()
    {
        let Some(declared) = template.parameters.get(name) else {
            return Err(TemplateError::new(format!(
                "binding names an undeclared parameter {name:?}"
            )));
        };
        let bound = parse_binding(spelling)
            .map_err(|error| TemplateError::new(format!("binding {name}: {error}")))?;
        if let Some(value) = &bound
            && value.kind() != declared.kind()
        {
            return Err(TemplateError::new(format!(
                "binding {name} is a {}; the template declares a {}",
                value.kind(),
                declared.kind()
            )));
        }
        values.insert(name.clone(), bound);
    }
    Ok(values)
}

#[path = "template_value.rs"]
pub mod value;
pub use value::{Item, Value, parse_binding, parse_value};

#[path = "template_expand.rs"]
mod expand;
pub use expand::{expand_check, expand_input};

#[cfg(test)]
#[path = "template_tests.rs"]
mod tests;
