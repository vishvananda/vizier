//! Expansion of a version 4 template into a version 3 case (see `template`).

use super::value::json_string as serde_json_string;
use super::{Instance, Kind, TemplateError, blocks, is_template, parse, scan, substitute, values};

/// Remove `text[start..end]` with the indentation before it, one blank line before that, and the newline after.
fn cut_line(text: &str, mut start: usize, mut end: usize) -> String {
    let line_start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    if text[line_start..start].trim().is_empty() {
        start = line_start;
        if text[..start].ends_with("\n\n") {
            start -= 1;
        }
    }
    if text[end..].starts_with('\n') {
        end += 1;
    }
    format!("{}{}", &text[..start], &text[end..])
}

/// Where a subject is defined and placed, as `(card keyword start, brace or alias start)` byte offsets, and how
/// often `@<subject>` appears at all.
struct SubjectSites {
    defined: Vec<(usize, usize)>,
    placed: Vec<(usize, usize)>,
    uses: usize,
}

/// Byte offsets of `card @<subject>` followed by `{` (a definition) or `as $` (a placement).
fn subject_sites(text: &str, subject: &str) -> Result<SubjectSites, TemplateError> {
    let mut visible = String::with_capacity(text.len());
    for (kind, start, end) in scan(text)? {
        match kind {
            Kind::String => visible.extend(std::iter::repeat_n('"', end - start)),
            Kind::Comment => visible.extend(std::iter::repeat_n(' ', end - start)),
            _ => visible.push_str(&text[start..end]),
        }
    }
    let text = visible.as_str();
    let needle = format!("@{subject}");
    let (mut defined, mut placed, mut uses) = (Vec::new(), Vec::new(), 0);
    let mut from = 0;
    while let Some(found) = text[from..].find(&needle) {
        let at = from + found;
        let after = at + needle.len();
        from = after;
        if text[after..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        uses += 1;
        let before = text[..at].trim_end();
        if !before.ends_with("card")
            || before[..before.len() - 4].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        let card_start = before.len() - 4;
        let rest = text[after..].trim_start();
        if rest.starts_with('{') {
            defined.push((card_start, text.len() - rest.len()));
        } else if let Some(alias) = rest.strip_prefix("as") {
            let alias = alias.trim_start();
            if rest[2..].starts_with(char::is_whitespace) && alias.starts_with('$') {
                placed.push((card_start, text.len() - alias.len()));
            }
        }
    }
    Ok(SubjectSites {
        defined,
        placed,
        uses,
    })
}

fn place_subject(
    text: &str,
    subject: &str,
    default_card: Option<&str>,
    card: Option<&str>,
) -> Result<String, TemplateError> {
    let SubjectSites {
        defined,
        placed,
        uses,
    } = subject_sites(text, subject)?;
    if let Some(default_card) = default_card {
        let [(start, alias)] = placed.as_slice() else {
            return Err(TemplateError::new(format!(
                "place the catalog subject @{subject} exactly once"
            )));
        };
        if !defined.is_empty() || uses != 1 {
            return Err(TemplateError::new(format!(
                "the catalog subject @{subject} must appear only in its placement"
            )));
        }
        let card = serde_json_string(card.unwrap_or(default_card));
        return Ok(format!(
            "{}card {card} as {}",
            &text[..*start],
            &text[*alias..]
        ));
    }
    let definitions = blocks(text)?
        .into_iter()
        .find(|block| block.0 == "definitions");
    let defined: Vec<_> = defined
        .into_iter()
        .filter(|(start, _)| {
            definitions
                .as_ref()
                .is_some_and(|block| block.2 < *start && *start < block.3)
        })
        .collect();
    if defined.len() != 1 || placed.len() != 1 || uses != 2 {
        return Err(TemplateError::new(format!(
            "the template must define @{subject} once and place it exactly once"
        )));
    }
    let Some(card) = card else {
        return Ok(text.to_owned());
    };
    let (start, alias) = placed[0];
    let card = serde_json_string(card);
    let text = format!("{}card {card} as {}", &text[..start], &text[alias..]);
    let (start, brace) = subject_sites(&text, subject)?.defined[0];
    let mut depth = 0usize;
    let mut end = brace;
    for (kind, _, stop) in scan(&text[brace..])? {
        match kind {
            Kind::Open => depth += 1,
            Kind::Close => {
                depth -= 1;
                if depth == 0 {
                    end = brace + stop;
                    break;
                }
            }
            _ => {}
        }
    }
    let line_start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    let begin = if text[line_start..start].trim().is_empty() {
        line_start
    } else {
        start
    };
    let joined = format!("{}{}", &text[..begin], text[end..].trim_start_matches('\n'));
    Ok(drop_empty_definitions(&joined))
}

/// Remove a `definitions { }` block left empty, with the newlines after it.
fn drop_empty_definitions(text: &str) -> String {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("definitions") {
            let rest = text[offset + "definitions".len()..].trim_start();
            if let Some(after) = rest.strip_prefix('{').map(str::trim_start)
                && let Some(after) = after.strip_prefix('}')
                && after.starts_with('\n')
            {
                return format!("{}{}", &text[..offset], after.trim_start_matches('\n'));
            }
        }
        offset += line.len();
    }
    text.to_owned()
}

/// Replace the value of the header line `name = ...;`.
fn header(text: &str, name: &str, value: &str) -> Result<String, TemplateError> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let field = line.trim_end_matches('\n');
        if let Some(rest) = field.strip_prefix(name)
            && rest.trim_start().starts_with('=')
            && field.ends_with(';')
        {
            let replaced = format!("{name} = {value};");
            return Ok(format!(
                "{}{replaced}{}",
                &text[..offset],
                &text[offset + field.len()..]
            ));
        }
        offset += line.len();
    }
    Err(TemplateError::new(format!(
        "the template must declare its {name} header"
    )))
}

fn header_string(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line
            .strip_prefix(name)?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        let value = rest.strip_suffix(';')?.trim();
        value
            .strip_prefix('"')?
            .strip_suffix('"')
            .map(str::to_owned)
    })
}

fn set_version_three(text: &str) -> String {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let field = line.trim_end_matches('\n');
        if field.starts_with("compliance") && field.contains('=') {
            return format!(
                "{}compliance = 3;{}",
                &text[..offset],
                &text[offset + field.len()..]
            );
        }
        offset += line.len();
    }
    text.to_owned()
}

/// The version 3 case: standalone with the defaults, or the instance with its card and bindings.
///
/// # Errors
/// Refuses ill-formed templates, placeholders outside version 4, and instances of non-templates.
pub fn expand_input(text: &str, instance: Option<&Instance>) -> Result<String, TemplateError> {
    if !is_template(text) {
        if text.contains("%{") || blocks(text)?.iter().any(|block| block.0 == "template") {
            return Err(TemplateError::new(
                "templates and placeholders need compliance = 4",
            ));
        }
        if instance.is_some() {
            return Err(TemplateError::new(
                "an instance needs a compliance = 4 template",
            ));
        }
        return Ok(text.to_owned());
    }
    let template = parse(text)?;
    let values = values(&template, instance)?;
    let template_id = header_string(text, "id")
        .ok_or_else(|| TemplateError::new("the template must declare its id header"))?;
    let (_, start, _, end) = blocks(text)?
        .into_iter()
        .find(|block| block.0 == "template")
        .ok_or_else(|| {
            TemplateError::new("a compliance = 4 case declares exactly one template block")
        })?;
    let mut text = set_version_three(&cut_line(text, start, end));
    text = place_subject(
        &text,
        &template.subject,
        template.default_card.as_deref(),
        instance.map(|instance| instance.card.as_str()),
    )?;
    if let Some(instance) = instance {
        text = header(&text, "id", &serde_json_string(&instance.case_id))?;
        text = header(
            &text,
            "case",
            &serde_json_string(&format!(
                "{} in the place of the generic card of {template_id}",
                instance.card
            )),
        )?;
        let tags: Vec<_> = instance
            .tags
            .iter()
            .map(|tag| serde_json_string(tag))
            .collect();
        text = header(&text, "tags", &format!("[{}]", tags.join(", ")))?;
    }
    substitute(&text, &values)
}

/// The template's check with its placeholders evaluated for the same instance.
///
/// # Errors
/// Refuses placeholders outside a version 4 template and ill-formed or undeclared ones.
pub fn expand_check(
    check: &str,
    template_text: &str,
    instance: Option<&Instance>,
) -> Result<String, TemplateError> {
    if !is_template(template_text) {
        if check.contains("%{") {
            return Err(TemplateError::new(
                "placeholders need a compliance = 4 template",
            ));
        }
        return Ok(check.to_owned());
    }
    substitute(check, &values(&parse(template_text)?, instance)?)
}
