//! Attribute the Oracle source text of node-lowered abilities.
//!
//! Oracle Grammar parses the face's source again for the selected reading
//! and attributes byte ranges to the AST leaves they spell. Each ability's
//! range becomes a source display. Reminder text drops. Symbols become
//! symbol tokens. A source name becomes a self-reference. A color word or
//! subtype becomes a display word with its form and linked article. Labels
//! and other names stay text.

use crate::gather::Gather as _;
use oracle_ir_grammar::display::{AstPath, DisplayRole, NodeTemplate, PathStep, WordForm};
use oracle_ir_grammar::engine::{CardReading, Engine};
use oracle_ir_grammar::export::SourceFace;
use oracle_ir_grammar::model::value::to_value;
use vizier_content_magic::{
    BasicLandType, DisplayWord, DisplayWordForm, DisplayWordValue, ManaColor, RulesTextToken,
};

use super::super::FaceReading;
use crate::catalog_builder::display::push_text;
use crate::{SourceDisplay, SourceToken};

/// Some sources list the ability word only in metadata. Preserve the
/// label on its poison threshold without changing the guard (rule 207.2c).
pub(super) fn bind_corrupted(
    keywords: &[String],
    positions: &mut Vec<(String, u32)>,
    abilities: &mut [crate::CompiledAbility],
) {
    if !keywords.iter().any(|keyword| keyword == "Corrupted") {
        return;
    }
    for ability in abilities {
        if matches!(ability.static_condition, Some(crate::EffectCondition::OpponentCountersAtLeast(threshold)) if threshold.counter == crate::CounterKind::Poison)
            && !positions.iter().any(|(_, line)| *line == ability.ordinal)
            && let Some(display) = &mut ability.display
        {
            display.tokens.insert(
                0,
                SourceToken::Fixed(RulesTextToken::Text("Corrupted — ".to_owned())),
            );
            positions.push(("Corrupted".to_owned(), ability.ordinal));
        }
    }
}

/// The source displays of the first `abilities` abilities of a face.
///
/// # Errors
/// Returns the detail when the source does not attribute to the reading,
/// or when an ability's text has a word the renderer cannot respell.
pub(super) fn attribute(
    engine: &Engine,
    face: &SourceFace,
    reading: &FaceReading,
    abilities: usize,
) -> Result<Vec<SourceDisplay>, String> {
    attribute_with_ranges(engine, face, reading, abilities).map(|(displays, _)| displays)
}

type AttributedDisplays = (Vec<SourceDisplay>, Vec<Option<std::ops::Range<usize>>>);

// Display attribution re-parses the selected reading. Supply the two
// other names from the same source relationship used by export::outcome.
fn meld_names(face: &SourceFace) -> Option<oracle_ir_grammar::tokens::MeldNames> {
    if face.identity["layout"] != "meld" {
        return None;
    }
    let parts = face.source["all_parts"].as_array()?;
    let mut partner = None;
    let mut result = None;
    let mut source = false;
    for part in parts {
        let slot = match part["component"].as_str()? {
            "meld_part" if part["name"] == face.name => {
                if source {
                    return None;
                }
                source = true;
                continue;
            }
            "meld_part" => &mut partner,
            "meld_result" => &mut result,
            _ => continue,
        };
        if slot.replace(part["name"].as_str()?).is_some() {
            return None;
        }
    }
    if !source {
        return None;
    }
    Some(oracle_ir_grammar::tokens::MeldNames {
        partner: partner?.to_owned(),
        result: result?.to_owned(),
    })
}

// A grouped ability can occupy multiple lines. The two adjacent ranges
// still delimit an omitted line without assuming one line per ability.
fn between_neighbors<'a>(
    text: &'a str,
    ranges: &[Option<std::ops::Range<usize>>],
    index: usize,
) -> Option<&'a str> {
    let left = ranges.get(index.checked_sub(1)?)?.as_ref()?;
    let right = ranges.get(index + 1)?.as_ref()?;
    let line = text
        .get(left.end..right.start)?
        .strip_prefix('\n')?
        .strip_suffix('\n')?;
    (!line.is_empty() && !line.contains('\n')).then_some(line)
}

/// The whole lines that the ranges of the neighbors of `index` leave. A
/// neighbor without a range leaves them unknown.
fn uncovered_lines<'a>(
    text: &'a str,
    ranges: &[Option<std::ops::Range<usize>>],
    index: usize,
) -> Option<&'a str> {
    let start = match index.checked_sub(1) {
        Some(left) => ranges.get(left)?.as_ref()?.end,
        None => 0,
    };
    let end = match ranges.get(index + 1) {
        Some(right) => right.as_ref()?.start,
        None => text.len(),
    };
    let between = text.get(start..end)?;
    let between = between.strip_prefix('\n').unwrap_or(between);
    let between = between.strip_suffix('\n').unwrap_or(between);
    (!between.is_empty()).then_some(between)
}

/// Attribute displays and retain the grammar's face-relative ability ranges.
/// A missing or disjoint range cannot establish shared ownership.
pub(super) fn attribute_with_ranges(
    engine: &Engine,
    face: &SourceFace,
    reading: &FaceReading,
    abilities: usize,
) -> Result<AttributedDisplays, String> {
    let (characteristics, printed) = face.context.as_ref().map_err(Clone::clone)?;
    let mut context =
        engine.card_input_context(&face.name, &face.text, characteristics, printed.clone())?;
    context.transform_front.clone_from(&face.transform_front);
    context.meld = meld_names(face);
    // A Station box describes its animation stage, not a base P/T.
    if context.station_present {
        context.characteristics.power_toughness = None;
    }
    let selected = CardReading {
        abilities: to_value(&reading.card.abilities).map_err(|error| error.to_string())?,
        notes: reading.notes.clone(),
    };
    let template = engine
        .display_source(&face.name, &face.text, &context, &selected)
        .map_err(|error| format!("display attribution: {error}"))?;
    let ranges: Vec<_> = (0..abilities)
        .map(|index| {
            let path = AstPath(vec![PathStep::Index(index)]);
            match attributed_or_reminder_range(&template, &path) {
                Ok(Some(range)) => Some(range),
                Ok(None) => wrapped_range(&template, &path, &reading.card.abilities[index])
                    .ok()
                    .flatten(),
                Err(_) => None,
            }
        })
        .gather();
    // A single printed ability can span disjoint clauses separated by
    // reminder text. All of the face's attributed spans belong to it.
    // The one casting branch of a face owns every sentence of its two spells,
    // also those outside its own occurrence.
    if abilities == 1
        && reading.card.abilities.len() == 1
        && (presented_cost_branch(&reading.card.abilities[0])
            || template
                .nodes
                .iter()
                .all(|node| node.path.0.as_slice() != [PathStep::Index(0)]))
    {
        let node = NodeTemplate {
            text: template.text,
            tokens: template.tokens,
            spans: template.spans,
        };
        return display(&node, &face.name).map(|display| (vec![display], ranges));
    }
    let isolated_line = |index: usize, line: &str| -> Result<NodeTemplate, String> {
        let selected = CardReading {
            abilities: to_value(&reading.card.abilities[index..=index])
                .map_err(|e| e.to_string())?,
            notes: reading.notes.clone(),
        };
        let one = engine
            .display_source(&face.name, line, &context, &selected)
            .map_err(|error| format!("display attribution of line {index}: {error}"))?;
        Ok(NodeTemplate {
            text: one.text,
            tokens: one.tokens,
            spans: one.spans,
        })
    };
    let displays = (0..abilities)
        .map(|index| {
            if context.station_present
                && crate::oracle_node::station::is_declaration(&reading.card.abilities[index])
            {
                return station_label(&template, index);
            }
            let path = AstPath(vec![PathStep::Index(index)]);
            let nested = if template.nodes.iter().any(|node| node.path == path) {
                None
            } else {
                wrapped_node(&template, &path, &reading.card.abilities[index])?
            };
            let node = match template.at(&path) {
                Ok(node) => node,
                Err(_) if nested.is_some() => nested.expect("checked nested node"),
                Err(_) if joined_reminder_node(&template, &path)?.is_some() => {
                    joined_reminder_node(&template, &path)?.expect("checked joined node")
                }
                // Schema 240 can omit outer ranges for a scoped ability
                // and its siblings. When there is one line per ability,
                // require the grammar to attribute that line to precisely
                // this AST in the original face context.
                Err(_)
                    if abilities == reading.card.abilities.len()
                        && face.text.lines().count() == abilities
                        && !template.nodes.iter().any(|node| node.path == path) =>
                {
                    let line = face.text.lines().nth(index).expect("one line per ability");
                    // Amplify's reminder identifies the source's creature types.
                    // Schema 240 omits its outer range and a line on its own
                    // lacks the selected face's context. Verify the complete
                    // numeric declaration against the attributed face above.
                    if let oracle_ir_grammar::model::ir::Ability::Mechanic {
                        mechanic: oracle_ir_grammar::model::ir::Mechanic::Amplify,
                        amount: Some(oracle_ir_grammar::model::ir::Expr::Constant(n)),
                        cost: None,
                        filter: None,
                    } = &reading.card.abilities[index]
                    {
                        let word = format!("Amplify {n}");
                        if crate::compiler_reminder::strip(line)
                            .map_err(|error| error.detail)?
                            .trim()
                            == word
                        {
                            let mut tokens = Vec::new();
                            push_text(&word, &mut tokens);
                            return Ok(SourceDisplay { tokens });
                        }
                    }
                    if let Some(node) =
                        final_presented_mechanic(&template, &reading.card.abilities, index)?
                    {
                        return display(&node, &face.name);
                    }
                    isolated_line(index, line)?
                }
                Err(_)
                    if abilities == reading.card.abilities.len()
                        && !template.nodes.iter().any(|node| node.path == path)
                        && let Some(line) = between_neighbors(&face.text, &ranges, index) =>
                {
                    // Recheck the exact selected ability in its face context.
                    isolated_line(index, line)?
                }
                // A final spell can span multiple lines after a separately
                // attributed declaration. Check the entire suffix against
                // the selected AST, including its semantic notes.
                Err(_)
                    if index > 0
                        && index + 1 == abilities
                        && abilities == reading.card.abilities.len()
                        && presented_spell(&reading.card.abilities[index])
                        && let Some(rest) = spell_suffix(&template, index) =>
                {
                    let selected = CardReading {
                        abilities: to_value(&reading.card.abilities[index..])
                            .map_err(|error| error.to_string())?,
                        notes: reading.notes.clone(),
                    };
                    let one = engine
                        .display_source(&face.name, rest, &context, &selected)
                        .map_err(|error| format!("spell attribution: {error}"))?;
                    NodeTemplate {
                        text: one.text,
                        tokens: one.tokens,
                        spans: one.spans,
                    }
                }
                // A rule that the grammar joins from several lines can
                // stand in the face without a range of its own. It owns the
                // lines between its neighbors. The grammar must read them as
                // precisely this AST.
                Err(_)
                    if abilities == reading.card.abilities.len()
                        && let Some(lines) = uncovered_lines(&face.text, &ranges, index) =>
                {
                    isolated_line(index, lines)?
                }
                Err(error) => {
                    return Err(format!("display attribution of ability {index}: {error}"));
                }
            };
            display(&node, &face.name)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((displays, ranges))
}

fn presented_cost_branch(ability: &oracle_ir_grammar::model::ir::Ability) -> bool {
    use oracle_ir_grammar::model::ir::Ability;
    if let Ability::WithPresentation { ability, .. } = ability {
        return presented_cost_branch(ability);
    }
    matches!(ability, Ability::CostBranch { .. })
}

fn presented_spell(ability: &oracle_ir_grammar::model::ir::Ability) -> bool {
    use oracle_ir_grammar::model::ir::Ability;
    matches!(ability, Ability::Spell { .. })
        || matches!(ability, Ability::WithPresentation {ability,..} if matches!(ability.as_ref(),Ability::Spell{..}))
}

fn spell_suffix(template: &oracle_ir_grammar::display::FaceTemplate, index: usize) -> Option<&str> {
    let mut start = 0;
    let mut lines = template.text.split_inclusive('\n');
    for ordinal in 0..index {
        let line = lines.next()?.strip_suffix('\n')?;
        let path = AstPath(vec![PathStep::Index(ordinal)]);
        if attributed_range(template, &path).ok()?? != (start..start + line.len()) {
            return None;
        }
        start += line.len() + 1;
    }
    let rest = template.text.get(start..)?;
    rest.contains('\n').then_some(rest)
}

/// An isolated line can lose the full face's semantic notes. Schema
/// 240 sometimes has only the reminder range for the last mechanic.
/// Require a complete selected reading, exact line ranges for every
/// earlier sibling and an attributed reminder ending the last line.
fn final_presented_mechanic(
    template: &oracle_ir_grammar::display::FaceTemplate,
    abilities: &[oracle_ir_grammar::model::ir::Ability],
    index: usize,
) -> Result<Option<NodeTemplate>, String> {
    use oracle_ir_grammar::model::ir::Ability;
    if index == 0
        || index + 1 != abilities.len()
        || !matches!(
            abilities.last(),
            Some(Ability::WithPresentation { ability, label: None, reminder: true })
                if matches!(ability.as_ref(), Ability::Mechanic { .. })
        )
    {
        return Ok(None);
    }
    let mut start = 0;
    for (ordinal, line) in template.text.lines().take(index).enumerate() {
        let path = AstPath(vec![PathStep::Index(ordinal)]);
        if attributed_range(template, &path)? != Some(start..start + line.len()) {
            return Ok(None);
        }
        start += line.len() + 1;
    }
    let end = template.text.len();
    if !template.spans.iter().any(|span| {
        matches!(span.role, DisplayRole::Reminder)
            && span.bytes.start > start
            && span.bytes.end == end
    }) || template.nodes.iter().any(|node| node.bytes.end > start)
    {
        return Ok(None);
    }
    let path = AstPath(vec![PathStep::Index(index)]);
    let mut selected = template.clone();
    selected
        .nodes
        .push(oracle_ir_grammar::display::DisplayNode {
            path: path.clone(),
            kind: oracle_ir_grammar::display::DisplayNodeKind::Ability,
            bytes: start..end,
        });
    selected
        .at(&path)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// A single AST node may have source occurrences on both sides of a
/// declared reminder. Join only gaps proved to contain whitespace and
/// reminder roles; never join independently printed operative clauses.
fn joined_reminder_node(
    template: &oracle_ir_grammar::display::FaceTemplate,
    path: &AstPath,
) -> Result<Option<NodeTemplate>, String> {
    let Some(joined) = reminder_range(template, path)? else {
        return Ok(None);
    };
    let mut selected = template.clone();
    selected.nodes.retain(|node| &node.path != path);
    selected
        .nodes
        .push(oracle_ir_grammar::display::DisplayNode {
            path: path.clone(),
            kind: oracle_ir_grammar::display::DisplayNodeKind::Ability,
            bytes: joined,
        });
    selected.nodes.sort_by(|a, b| {
        (&a.path, a.bytes.start, a.bytes.end).cmp(&(&b.path, b.bytes.start, b.bytes.end))
    });
    selected
        .at(path)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// Recover the original face range only when every gap is an attributed
/// reminder or whitespace. The same proof is used for display and binding.
fn reminder_range(
    template: &oracle_ir_grammar::display::FaceTemplate,
    path: &AstPath,
) -> Result<Option<std::ops::Range<usize>>, String> {
    let mut ranges: Vec<_> = template
        .nodes
        .iter()
        .filter(|node| &node.path == path)
        .map(|node| node.bytes.clone())
        .collect();
    if ranges.len() < 2 {
        return Ok(None);
    }
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut joined = ranges[0].clone();
    for range in &ranges[1..] {
        if range.start > joined.start && range.start < joined.end && range.end > joined.end {
            return Ok(None);
        }
        if range.start > joined.end {
            let mut cursor = joined.end;
            for span in template.spans.iter().filter(|span| {
                matches!(span.role, DisplayRole::Reminder)
                    && span.bytes.start >= joined.end
                    && span.bytes.end <= range.start
            }) {
                if span.bytes.start < cursor {
                    continue;
                }
                if !template
                    .text
                    .get(cursor..span.bytes.start)
                    .is_some_and(|gap| gap.trim().is_empty())
                {
                    return Ok(None);
                }
                cursor = span.bytes.end;
            }
            if !template
                .text
                .get(cursor..range.start)
                .is_some_and(|gap| gap.trim().is_empty())
            {
                return Ok(None);
            }
        }
        joined.end = joined.end.max(range.end);
    }
    if template.text.get(joined.clone()).is_none() {
        return Err("display node has an invalid source range".into());
    }
    Ok(Some(joined))
}

fn attributed_or_reminder_range(
    template: &oracle_ir_grammar::display::FaceTemplate,
    path: &AstPath,
) -> Result<Option<std::ops::Range<usize>>, String> {
    match attributed_range(template, path) {
        Ok(range) => Ok(range),
        Err(error) => reminder_range(template, path)?.ok_or(error).map(Some),
    }
}

/// A presentation or scope wrapper can lack its own occurrence while its
/// enclosed ability has an independently attributed range. Only follow the
/// typed wrapper edge; `at` still rejects disjoint or conflicting occurrences.
/// A label belongs to the wrapper and cannot be recovered from its child.
fn wrapped_node(
    template: &oracle_ir_grammar::display::FaceTemplate,
    root: &AstPath,
    ability: &oracle_ir_grammar::model::ir::Ability,
) -> Result<Option<NodeTemplate>, String> {
    use oracle_ir_grammar::model::ir::Ability;
    let (variant, child) = if let Ability::WithPresentation {
        label: None,
        ability,
        ..
    } = ability
    {
        ("WithPresentation", ability.as_ref())
    } else if let Ability::Scoped { ability, .. } = ability {
        ("Scoped", ability.as_ref())
    } else {
        return Ok(None);
    };
    let mut path = root.clone();
    path.0.push(PathStep::Variant(variant.to_owned()));
    path.0.push(PathStep::Field("ability".to_owned()));
    if attributed_or_reminder_range(template, &path)?.is_some() {
        match template.at(&path) {
            Ok(node) => Ok(Some(node)),
            Err(error) => joined_reminder_node(template, &path)?
                .map(Some)
                .ok_or_else(|| format!("display attribution of wrapped ability: {error}")),
        }
    } else {
        wrapped_node(template, &path, child)
    }
}

/// Retain the same source ownership that `wrapped_node` uses for display.
/// Only transparent typed wrapper edges can supply an absent outer range.
fn wrapped_range(
    template: &oracle_ir_grammar::display::FaceTemplate,
    root: &AstPath,
    ability: &oracle_ir_grammar::model::ir::Ability,
) -> Result<Option<std::ops::Range<usize>>, String> {
    use oracle_ir_grammar::model::ir::Ability;
    let (variant, child) = if let Ability::WithPresentation {
        label: None,
        ability,
        ..
    } = ability
    {
        ("WithPresentation", ability.as_ref())
    } else if let Ability::Scoped { ability, .. } = ability {
        ("Scoped", ability.as_ref())
    } else {
        return Ok(None);
    };
    let mut path = root.clone();
    path.0.push(PathStep::Variant(variant.to_owned()));
    path.0.push(PathStep::Field("ability".to_owned()));
    if let Some(range) = attributed_or_reminder_range(template, &path)? {
        Ok(Some(range))
    } else {
        wrapped_range(template, &path, child)
    }
}

/// The original face-relative range of a typed node. Shared printed clauses
/// can be bound by comparing these ranges before displays lose their origin.
/// Multiple occurrences must describe one containing range or adjacent
/// clauses, as in `FaceTemplate::at`; disjoint occurrences are refused.
pub(super) fn attributed_range(
    template: &oracle_ir_grammar::display::FaceTemplate,
    path: &AstPath,
) -> Result<Option<std::ops::Range<usize>>, String> {
    let mut ranges = template.nodes.iter().filter(|node| &node.path == path);
    let Some(first) = ranges.next() else {
        return Ok(None);
    };
    let mut bytes = first.bytes.clone();
    for node in ranges {
        let range = &node.bytes;
        if range.start <= bytes.start && range.end >= bytes.end {
            bytes = range.clone();
        } else if range.start >= bytes.end
            && template
                .text
                .get(bytes.end..range.start)
                .is_some_and(|gap| gap.trim().is_empty())
        {
            bytes.end = range.end;
        } else if range.start < bytes.start || range.end > bytes.end {
            return Err("display node consists of multiple source pieces".into());
        }
    }
    if template.text.get(bytes.clone()).is_none() {
        return Err("display node has an invalid source range".into());
    }
    Ok(Some(bytes))
}

/// Schema 240 binds Station with its symbols. The declaration either
/// shares the whole range or has no separate range when a reminder is
/// present. Its one fixed word immediately precedes the first symbol.
fn station_label(
    template: &oracle_ir_grammar::display::FaceTemplate,
    index: usize,
) -> Result<SourceDisplay, String> {
    let start = template
        .nodes
        .iter()
        .filter(|node| node.path.0.as_slice() == [PathStep::Index(index + 1)])
        .map(|node| node.bytes.start)
        .min()
        .ok_or("station symbol has no source range")?;
    let label = template
        .text
        .get(..start)
        .and_then(|text| text.trim_end().lines().next_back())
        .ok_or("station has no separate declaration line")?;
    let stripped = crate::compiler_reminder::strip(label).map_err(|error| error.detail)?;
    let word = stripped.trim_end();
    if word != "Station" {
        return Err("station source does not match the printed declaration".into());
    }
    let mut tokens = Vec::new();
    push_text(word, &mut tokens);
    Ok(SourceDisplay { tokens })
}

/// The reminder stripper preserves byte offsets with spaces. When the
/// next byte is punctuation, the display joins it to the preceding token.
/// Keep the original padded source for all range and declaration checks.
pub(super) fn without_reminder_padding(source: &str, padded: &str) -> String {
    let mut text = String::with_capacity(padded.len());
    for (offset, c) in padded.char_indices() {
        if matches!(c, '.' | ',' | ';' | ':' | '!' | '?')
            && offset > 0
            && source.as_bytes().get(offset - 1) == Some(&b')')
        {
            text.truncate(text.trim_end_matches(' ').len());
        }
        text.push(c);
    }
    text
}

#[test]
fn punctuation_after_a_reminder_preserves_the_other_boundaries() {
    let source = "A (nested (text)), B (text) C. D  .\nE (text).";
    let padded = crate::compiler_reminder::strip(source).unwrap();
    assert_eq!(
        without_reminder_padding(source, &padded),
        "A, B        C. D  .\nE."
    );
}

/// The printed text of a source display.
pub(super) fn plain_text(display: &SourceDisplay, name: &str) -> String {
    let mut text = String::new();
    for token in &display.tokens {
        match token {
            SourceToken::Fixed(
                RulesTextToken::Text(value) | RulesTextToken::Word(DisplayWord { text: value, .. }),
            )
            | SourceToken::Subtype { text: value, .. } => {
                text.push_str(value);
            }
            SourceToken::Fixed(RulesTextToken::ManaSymbol(symbol)) => {
                text.push_str(&vizier_content_magic::mana_symbol_text(symbol));
            }
            SourceToken::Fixed(RulesTextToken::TapSymbol) => text.push_str("{T}"),
            SourceToken::Fixed(RulesTextToken::UntapSymbol) => text.push_str("{Q}"),
            SourceToken::SelfName { short: false } => text.push_str(name),
            SourceToken::SelfName { short: true } => {
                text.push_str(vizier_content_magic::short_card_name(name));
            }
            SourceToken::Fixed(_) => text.push('\u{fffd}'),
        }
    }
    text
}

fn display(node: &NodeTemplate, name: &str) -> Result<SourceDisplay, String> {
    let short = vizier_content_magic::short_card_name(name);
    let mut tokens = Vec::new();
    // Some templates preserve the full printed text of a plain clause
    // without a reminder annotation. Use the same balanced delimiters and
    // line boundaries as the face, before turning symbols into tokens.
    if node.spans.is_empty() && node.text.contains('(') {
        let stripped = crate::compiler_reminder::strip(&node.text).map_err(|error| error.detail)?;
        let printed = without_reminder_padding(&node.text, &stripped)
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n");
        push_text(printed.trim_start(), &mut tokens);
        return Ok(SourceDisplay { tokens });
    }
    let mut cursor = 0;
    // A mechanic can share a template with its body. When the grammar
    // annotates the body alone, keep those byte ranges and remove only
    // the balanced reminder in the otherwise plain declaration.
    if let Some((header, _)) = node.text.split_once('\n')
        && let Some(start) = header.find('(')
        && header.ends_with(')')
        && node
            .spans
            .iter()
            .all(|span| span.bytes.start > header.len())
    {
        let stripped = crate::compiler_reminder::strip(header).map_err(|error| error.detail)?;
        if stripped[start..].trim().is_empty() {
            push_text(stripped.trim_end(), &mut tokens);
            cursor = header.len();
        }
    }
    // The grammar can also annotate words within a reminder, name or
    // label. Only the enclosing span contributes to the display.
    let mut protected = 0;
    let mut protected_label = false;
    let mut protected_name_start = None;
    for span in &node.spans {
        // Validate even suppressed nested spans: an invalid byte boundary must
        // never become invisible merely because it sits inside a label.
        let spelled = node
            .text
            .get(span.bytes.clone())
            .ok_or("display span is not a source range")?;
        if span.bytes.start < protected {
            // The short and full forms of another card's name can start
            // at the same byte. Both are literal, even if the shorter
            // span comes first. Crossing ranges remain invalid.
            if protected_name_start == Some(span.bytes.start)
                && matches!(span.role, DisplayRole::ProtectedName)
            {
                protected = protected.max(span.bytes.end);
                continue;
            }
            if span.bytes.end > protected {
                return Err("display spans overlap".into());
            }
            // A label protects its words from substitution, but does not
            // turn a nested reminder into printed rules text.
            if !(protected_label && matches!(span.role, DisplayRole::Reminder)) {
                continue;
            }
        }
        if span.bytes.start < cursor {
            return Err("display spans overlap".into());
        }
        let token = match &span.role {
            DisplayRole::Reminder => {
                push_text(node.text[cursor..span.bytes.start].trim_end(), &mut tokens);
                cursor = span.bytes.end;
                if tokens.is_empty() {
                    // A leading reminder (for example CR 714.3a) can
                    // occupy its own line before the first printed clause.
                    cursor = node.text.len() - node.text[cursor..].trim_start().len();
                }
                if cursor >= protected {
                    protected = cursor;
                    protected_label = false;
                }
                continue;
            }
            DisplayRole::SourceName | DisplayRole::GrantingName if spelled == name => {
                SourceToken::SelfName { short: false }
            }
            DisplayRole::SourceName | DisplayRole::GrantingName if spelled == short => {
                SourceToken::SelfName { short: true }
            }
            DisplayRole::SourceName | DisplayRole::GrantingName => continue,
            DisplayRole::ProtectedName | DisplayRole::Label => {
                protected = span.bytes.end;
                protected_label = matches!(span.role, DisplayRole::Label);
                protected_name_start = (!protected_label).then_some(span.bytes.start);
                continue;
            }
            DisplayRole::Color { value, form } => {
                let color = color(value)?;
                let form = word_form(*form);
                check(vizier_content_magic::color_spelling(color, form), spelled)?;
                SourceToken::Fixed(RulesTextToken::Word(DisplayWord {
                    value: DisplayWordValue::Color(color),
                    form,
                    article: article(node, span)?,
                    text: spelled.to_owned(),
                }))
            }
            DisplayRole::BasicLandType { value, form } => {
                let land = BasicLandType::ALL
                    .into_iter()
                    .find(|land| land.oracle_name() == value)
                    .ok_or_else(|| format!("unknown basic land type {value}"))?;
                // A substitution must know which number to spell.
                if *form == WordForm::Invariant {
                    return Err(format!("the number of {spelled} is unresolved"));
                }
                let form = word_form(*form);
                check(
                    vizier_content_magic::basic_land_type_spelling(land, form),
                    spelled,
                )?;
                subtype(value, form, article(node, span)?, spelled)
            }
            DisplayRole::CreatureType { value, form } => {
                // The registry names a creature type as the Comprehensive
                // Rules spell it, which a target filter reads too.
                let name = crate::oracle_node::vocabulary::registered_creature_type(value)
                    .ok_or_else(|| format!("unregistered creature type {value}"))?;
                subtype(name, word_form(*form), article(node, span)?, spelled)
            }
        };
        push_text(&node.text[cursor..span.bytes.start], &mut tokens);
        tokens.push(token);
        cursor = span.bytes.end;
    }
    push_text(&node.text[cursor..], &mut tokens);
    Ok(SourceDisplay {
        tokens: without_reminders(tokens),
    })
}

/// The grammar marks the reminders that its own rules read. Another
/// reminder, such as one that explains a mana symbol, stays in the template.
/// The printed lines have no parentheses, so a display has none either.
fn without_reminders(tokens: Vec<SourceToken>) -> Vec<SourceToken> {
    let opens = |token: &SourceToken| matches!(token, SourceToken::Fixed(RulesTextToken::Text(text)) if text.contains('('));
    if !tokens.iter().any(opens) {
        return tokens;
    }
    let mut result: Vec<SourceToken> = Vec::with_capacity(tokens.len());
    let mut depth = 0_usize;
    for token in tokens {
        let SourceToken::Fixed(RulesTextToken::Text(text)) = token else {
            if depth == 0 {
                result.push(token);
            }
            continue;
        };
        let mut kept = String::with_capacity(text.len());
        for character in text.chars() {
            match character {
                '(' => {
                    if depth == 0 {
                        kept.truncate(kept.trim_end_matches(' ').len());
                        if kept.is_empty()
                            && let Some(SourceToken::Fixed(RulesTextToken::Text(last))) =
                                result.last_mut()
                        {
                            last.truncate(last.trim_end_matches(' ').len());
                        }
                    }
                    depth += 1;
                }
                ')' if depth > 0 => depth -= 1,
                _ if depth == 0 => kept.push(character),
                _ => {}
            }
        }
        if !kept.is_empty() {
            result.push(SourceToken::Fixed(RulesTextToken::Text(kept)));
        }
    }
    result
}

fn subtype(value: &str, form: DisplayWordForm, article: bool, spelled: &str) -> SourceToken {
    SourceToken::Subtype {
        name: value.to_owned(),
        form,
        article,
        text: spelled.to_owned(),
    }
}

/// Whether an article precedes the word with one space between them.
fn article(
    node: &NodeTemplate,
    span: &oracle_ir_grammar::display::DisplaySpan,
) -> Result<bool, String> {
    let Some(article) = &span.article else {
        return Ok(false);
    };
    if node.text.get(article.end..span.bytes.start) == Some(" ") {
        Ok(true)
    } else {
        Err("an article is not adjacent to its word".into())
    }
}

/// Refuse a word that its value's spelling in its form does not print.
fn check(spelling: Option<String>, spelled: &str) -> Result<(), String> {
    match spelling {
        Some(spelling) if spelling.eq_ignore_ascii_case(spelled) => Ok(()),
        Some(_) | None => Err(format!("{spelled} is not a spelling of its value")),
    }
}

fn color(value: &str) -> Result<ManaColor, String> {
    Ok(match value {
        "White" => ManaColor::White,
        "Blue" => ManaColor::Blue,
        "Black" => ManaColor::Black,
        "Red" => ManaColor::Red,
        "Green" => ManaColor::Green,
        _ => return Err(format!("unknown color {value}")),
    })
}

const fn word_form(form: WordForm) -> DisplayWordForm {
    match form {
        WordForm::Singular => DisplayWordForm::Singular,
        WordForm::Plural => DisplayWordForm::Plural,
        WordForm::Invariant => DisplayWordForm::Invariant,
        WordForm::Non => DisplayWordForm::Non,
        WordForm::Walk => DisplayWordForm::Walk,
    }
}

/// Some readings attribute the whole comma-separated keyword line to
/// several nodes, or to the final node after a series of single fragments.
/// Refine those displays only if every fragment already belongs to a
/// keyword and each original display agrees with the partition.
pub(super) fn split_keyword_lines(keywords: &[bool], displays: &mut [SourceDisplay]) {
    for i in 0..displays.len() {
        if !keywords[i] {
            continue;
        }
        let parts = split_keyword_display(&displays[i]);
        if parts.len() < 2 {
            continue;
        }
        let n = parts.len();
        for start in [Some(i), (i + 1).checked_sub(n)].into_iter().flatten() {
            let Some(group) = displays.get(start..start + n) else {
                continue;
            };
            if keywords[start..start + n].iter().all(|keyword| *keyword)
                && group
                    .iter()
                    .zip(&parts)
                    .enumerate()
                    .all(|(offset, (original, part))| {
                        if original == &displays[i] || original == part {
                            return true;
                        }
                        // Repeated protection qualities may each own the
                        // remaining suffix, including its initial comma.
                        // Require the entire typed suffix at this position.
                        let tail = split_keyword_display(original);
                        offset > 0
                            && tail.first().is_some_and(|head| head.tokens.is_empty())
                            && tail[1..] == parts[offset..]
                    })
            {
                displays[start..start + n].clone_from_slice(&parts);
                break;
            }
        }
    }
}

/// Split only separators in attributed text tokens. In particular, retain
/// typed color and land-type words, symbols and names in their original
/// fragments so text-changing effects still see the grammar's operands.
fn split_keyword_display(display: &SourceDisplay) -> Vec<SourceDisplay> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            // "Trample; rampage 2" separates its keywords as a comma does.
            for (index, piece) in text.replace("; ", ", ").split(", ").enumerate() {
                if index != 0 {
                    parts.push(SourceDisplay {
                        tokens: std::mem::take(&mut current),
                    });
                }
                if !piece.is_empty() {
                    push_text(piece, &mut current);
                }
            }
        } else {
            current.push(token.clone());
        }
    }
    parts.push(SourceDisplay { tokens: current });
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_clause_requires_identical_attributed_ranges_and_consumes_text() {
        use crate::oracle_node::{NodeAbility, NodeKeyword};
        let nodes = || {
            vec![
                NodeAbility::Keyword(NodeKeyword { name: "Flying" }),
                NodeAbility::Keyword(NodeKeyword { name: "Flying" }),
            ]
        };
        let display = SourceDisplay {
            tokens: vec![text("Flying")],
        };
        let bind = |ranges: &[Option<std::ops::Range<usize>>], lines: Vec<String>| {
            super::super::printed_lines_with_ranges(
                nodes(),
                vec![display.clone(), display.clone()],
                lines,
                "Probe",
                &[false, false],
                ranges,
            )
        };
        let shared = [Some(0..6), Some(0..6)];
        let bound = bind(&shared, vec!["Flying".into()]).unwrap();
        assert_eq!(bound[0].line, bound[1].line);
        assert_eq!(bound[0].display, bound[1].display);
        assert!(bind(&[Some(0..6), Some(7..13)], vec!["Flying".into()]).is_err());
        assert!(bind(&[None, None], vec!["Flying".into()]).is_err());
        assert!(bind(&shared, vec!["Flying".into(), "Unconsumed".into()]).is_err());
        assert!(bind(&shared, vec!["Flying extra".into()]).is_err());
    }

    #[test]
    fn multiline_padding_consumes_every_printed_clause() {
        use crate::oracle_node::{NodeAbility, NodeKeyword};
        let bind = |lines: Vec<String>| {
            super::super::printed_lines_with_ranges(
                vec![NodeAbility::Keyword(NodeKeyword { name: "Flying" })],
                vec![SourceDisplay {
                    tokens: vec![text("First clause.\nSecond clause.")],
                }],
                lines,
                "Probe",
                &[false],
                &[None],
            )
        };
        assert!(bind(vec!["First    clause.".into(), "Second clause.".into()]).is_ok());
        assert!(
            bind(vec![
                "First    clause.".into(),
                "Second clause. Extra".into()
            ])
            .is_err()
        );
        assert!(bind(vec!["First clause.".into()]).is_err());
        assert!(
            bind(vec![
                "First clause.".into(),
                "Second clause.".into(),
                "Extra".into()
            ])
            .is_err()
        );
    }

    #[test]
    fn modal_bullets_remain_one_display_and_require_complete_consumption() {
        use crate::oracle_node::{NodeAbility, NodeKeyword};
        let bind = |printed: &str| {
            super::super::printed_lines_with_ranges(
                vec![NodeAbility::Keyword(NodeKeyword { name: "Flying" })],
                vec![SourceDisplay {
                    tokens: vec![text("Choose one —\n• First mode.\n• Second mode.")],
                }],
                vec![printed.into()],
                "Probe",
                &[false],
                &[Some(0..39)],
            )
        };
        let lines = bind("Choose one —\n• First mode.\n• Second mode.").unwrap();
        assert_eq!(
            plain_text(&lines[0].display, "Probe"),
            "Choose one —\n• First mode.\n• Second mode."
        );
        assert!(bind("Choose one —\n• First mode.\n• Second mode. Extra").is_err());
        assert!(bind("Choose one —\n• First mode.").is_err());
    }

    #[test]
    fn multiline_teamwork_binds_printed_clauses_in_normal_mode() {
        use crate::oracle_node::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "150f920c-c942-4feb-824f-79dd9b531687",
            "name": "Repulsor Blast", "layout": "normal", "mana_cost": "{3}{R}",
            "type_line": "Sorcery", "keywords": ["Teamwork"],
            "oracle_text": "Teamwork 2 (As an additional cost to cast this spell, you may tap any number of creatures you control with total power 2 or more.)\nRepulsor Blast deals 5 damage to target creature. If this spell was cast using teamwork, it also deals 2 damage to that creature's controller."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities
                .iter()
                .any(|ability| vizier_content_magic::decode_teamwork(&ability.program) == Some(2))
        );
        assert!(
            card.abilities
                .iter()
                .any(
                    |ability| ability.program.operations.iter().any(|op| matches!(
                        op,
                        vizier_rules::Operation::Query {
                            kind: vizier_rules::QueryKind::SpellUsedTeamwork,
                            ..
                        }
                    ))
                )
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Teamwork 2\nRepulsor Blast deals 5 damage to target creature. If this spell was cast using teamwork, it also deals 2 damage to that creature's controller."
        );
    }

    #[test]
    fn keyword_partition_retains_typed_words_and_refuses_unrelated_fragments() {
        use crate::oracle_node::{NodeAbility, NodeKeyword};
        let word = subtype("Forest", DisplayWordForm::Walk, false, "forestwalk");
        let full = SourceDisplay {
            tokens: vec![text("Flying, "), word.clone(), text(", vigilance")],
        };
        let abilities = ["Flying", "Forestwalk", "Vigilance"]
            .map(|name| NodeAbility::Keyword(NodeKeyword { name }));
        let mut displays = vec![full.clone(); 3];
        split_keyword_lines(
            &abilities
                .iter()
                .map(super::super::is_keyword)
                .collect::<Vec<_>>(),
            &mut displays,
        );
        assert_eq!(displays[0].tokens, vec![text("Flying")]);
        assert_eq!(displays[1].tokens, vec![word]);
        assert_eq!(displays[2].tokens, vec![text("vigilance")]);

        let unrelated = SourceDisplay {
            tokens: vec![text("haste")],
        };
        let mut displays = vec![full.clone(), unrelated.clone(), full.clone()];
        split_keyword_lines(
            &abilities
                .iter()
                .map(super::super::is_keyword)
                .collect::<Vec<_>>(),
            &mut displays,
        );
        assert_eq!(displays, vec![full.clone(), unrelated, full]);
    }

    #[test]
    fn keyword_partition_consumes_exactly_one_line() {
        use crate::oracle_node::{FaceRefusal, NodeAbility, NodeKeyword};
        let abilities = || {
            ["Flying", "Forestwalk"]
                .map(|name| NodeAbility::Keyword(NodeKeyword { name }))
                .to_vec()
        };
        let full = SourceDisplay {
            tokens: vec![
                text("Flying, "),
                subtype("Forest", DisplayWordForm::Walk, false, "forestwalk"),
            ],
        };
        let mut displays = vec![full.clone(); 2];
        split_keyword_lines(
            &abilities()
                .iter()
                .map(super::super::is_keyword)
                .collect::<Vec<_>>(),
            &mut displays,
        );
        assert!(
            super::super::printed_lines(
                abilities(),
                displays.clone(),
                vec!["Flying, forestwalk".into()],
                "Probe"
            )
            .is_ok()
        );
        assert!(matches!(
            super::super::printed_lines(
                abilities(),
                displays.clone(),
                vec!["Flying, forestwalk, haste".into()],
                "Probe"
            ),
            Err(FaceRefusal::UnconsumedText)
        ));
        assert!(super::super::printed_lines(abilities(), displays, vec![], "Probe").is_err());
    }

    #[test]
    fn cycling_partition_keeps_subtype_words_and_rejects_extra_text() {
        use crate::oracle_node::{NodeAbility, NodeKeyword};
        let abilities = || {
            ["Flying", "Flying"]
                .map(|name| NodeAbility::Keyword(NodeKeyword { name }))
                .to_vec()
        };
        let full = SourceDisplay {
            tokens: vec![
                subtype("Mountain", DisplayWordForm::Singular, false, "Mountain"),
                text("cycling {2}, "),
                subtype("Forest", DisplayWordForm::Singular, false, "Forest"),
                text("cycling {2}"),
            ],
        };
        let mut displays = vec![full.clone(), full];
        split_keyword_lines(&[true, true], &mut displays);
        assert!(
            matches!(&displays[0].tokens[0], SourceToken::Subtype { name, .. } if name == "Mountain")
        );
        assert!(
            matches!(&displays[1].tokens[0], SourceToken::Subtype { name, .. } if name == "Forest")
        );
        assert!(
            super::super::printed_lines_with_keywords(
                abilities(),
                displays.clone(),
                vec!["Mountaincycling {2}, Forestcycling {2}".into()],
                "Probe",
                &[true, true]
            )
            .is_ok()
        );
        assert!(
            super::super::printed_lines_with_keywords(
                abilities(),
                displays,
                vec!["Mountaincycling {2}, Forestcycling {2}, haste".into()],
                "Probe",
                &[true, true]
            )
            .is_err()
        );
    }

    #[test]
    fn label_with_nested_reminder_preserves_only_printed_label() {
        use oracle_ir_grammar::display::DisplaySpan;
        let text = "Vivid (reminder) — black creature";
        let span = |bytes, role| DisplaySpan {
            bytes,
            operands: vec![],
            enclosing_operands: vec![],
            article: None,
            role,
        };
        let node = NodeTemplate {
            text: text.into(),
            tokens: vec![],
            spans: vec![
                span(0..20, DisplayRole::Label),
                span(6..16, DisplayRole::Reminder),
                span(
                    21..26,
                    DisplayRole::Color {
                        value: "Black".into(),
                        form: WordForm::Invariant,
                    },
                ),
            ],
        };
        let result = display(&node, "Probe").unwrap();
        assert_eq!(plain_text(&result, "Probe"), "Vivid — black creature");
        assert!(result.tokens.iter().any(|token| matches!(
            token,
            SourceToken::Fixed(RulesTextToken::Word(DisplayWord {
                value: DisplayWordValue::Color(ManaColor::Black),
                ..
            }))
        )));
    }

    #[test]
    fn nested_display_ranges_must_be_valid_and_contained() {
        use oracle_ir_grammar::display::DisplaySpan;
        let span = |bytes, role| DisplaySpan {
            bytes,
            operands: vec![],
            enclosing_operands: vec![],
            article: None,
            role,
        };
        let mut node = NodeTemplate {
            text: "Élan (note) — text".into(),
            tokens: vec![],
            spans: vec![
                span(0..16, DisplayRole::Label),
                span(1..2, DisplayRole::Reminder),
            ],
        };
        assert!(display(&node, "Probe").is_err());
        node.spans[1].bytes = 7..18;
        assert!(display(&node, "Probe").is_err());
    }

    #[test]
    fn printed_line_refuses_an_unbound_display() {
        assert!(matches!(
            super::super::printed_lines(
                vec![],
                vec![SourceDisplay { tokens: vec![] }],
                vec![],
                "Probe",
            ),
            Err(crate::oracle_node::FaceRefusal::MissingLine)
        ));
    }

    #[test]
    fn wrapped_ranges_are_typed_and_disjoint_occurrences_refuse() {
        use oracle_ir_grammar::display::{DisplayNode, DisplayNodeKind, FaceTemplate};
        use oracle_ir_grammar::model::ir::Ability;
        let ability: Ability = serde_json::from_value(serde_json::json!({
            "kind": "WithPresentation", "args": {
                "label": null, "reminder": true,
                "ability": { "kind": "Keyword", "args": { "kind": "Flying" } }
            }
        }))
        .unwrap();
        let root = AstPath(vec![PathStep::Index(0)]);
        let path = AstPath(vec![
            PathStep::Index(0),
            PathStep::Variant("WithPresentation".into()),
            PathStep::Field("ability".into()),
        ]);
        let mut template = FaceTemplate {
            format_version: 1,
            schema_version: 240,
            grammar: String::new(),
            text: "Flying and flying".into(),
            tokens: vec![],
            spans: vec![],
            nodes: vec![DisplayNode {
                path: path.clone(),
                kind: DisplayNodeKind::Ability,
                bytes: 0..6,
            }],
        };
        assert_eq!(attributed_range(&template, &path).unwrap(), Some(0..6));
        assert_eq!(attributed_range(&template, &root).unwrap(), None);
        assert_eq!(
            wrapped_range(&template, &root, &ability).unwrap(),
            Some(0..6)
        );
        let selected = wrapped_node(&template, &root, &ability).unwrap().unwrap();
        assert_eq!(selected.text, "Flying");
        template.nodes.push(DisplayNode {
            path,
            kind: DisplayNodeKind::Ability,
            bytes: 11..17,
        });
        assert!(attributed_range(&template, &template.nodes[0].path).is_err());
        assert!(wrapped_node(&template, &root, &ability).is_err());
        assert!(wrapped_range(&template, &root, &ability).is_err());
    }

    #[test]
    fn wrapped_reminder_spans_keep_their_source_range() {
        use oracle_ir_grammar::display::{DisplayNode, DisplayNodeKind, DisplaySpan, FaceTemplate};
        use oracle_ir_grammar::model::ir::Ability;
        let ability: Ability = serde_json::from_value(serde_json::json!({
            "kind": "WithPresentation", "args": {
                "label": null, "reminder": true,
                "ability": { "kind": "Keyword", "args": { "kind": "Flying" } }
            }
        }))
        .unwrap();
        let root = AstPath(vec![PathStep::Index(0)]);
        let child = AstPath(vec![
            PathStep::Index(0),
            PathStep::Variant("WithPresentation".into()),
            PathStep::Field("ability".into()),
        ]);
        let mut template = FaceTemplate {
            format_version: 1,
            schema_version: 240,
            grammar: String::new(),
            text: "First. (Note.) Second.".into(),
            tokens: vec![],
            nodes: vec![
                DisplayNode {
                    path: child.clone(),
                    kind: DisplayNodeKind::Ability,
                    bytes: 0..6,
                },
                DisplayNode {
                    path: child,
                    kind: DisplayNodeKind::Ability,
                    bytes: 15..22,
                },
            ],
            spans: vec![DisplaySpan {
                bytes: 7..14,
                operands: vec![],
                enclosing_operands: vec![],
                article: None,
                role: DisplayRole::Reminder,
            }],
        };
        assert_eq!(
            wrapped_range(&template, &root, &ability).unwrap(),
            Some(0..22)
        );
        let node = wrapped_node(&template, &root, &ability).unwrap().unwrap();
        assert_eq!(
            plain_text(&display(&node, "Probe").unwrap(), "Probe"),
            "First. Second."
        );
        template.spans.clear();
        assert!(wrapped_range(&template, &root, &ability).is_err());
        assert!(wrapped_node(&template, &root, &ability).is_err());
    }

    #[test]
    fn three_protection_qualities_keep_one_printed_line_in_normal_mode() {
        use crate::oracle_node::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "da790c72-63e7-4955-9435-d073767f9bb5",
            "name": "Oversoul of Dusk", "layout": "normal",
            "mana_cost": "{G/W}{G/W}{G/W}{G/W}{G/W}",
            "type_line": "Creature — Spirit Avatar", "power": "5", "toughness": "5",
            "oracle_text": "Protection from blue, from black, and from red",
            "keywords": ["Protection"]
        }))
        .unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert_eq!(card.abilities.len(), 3);
        assert!(card.abilities.iter().all(|ability| ability.ordinal == 0));
        assert_ne!(card.abilities[0].program, card.abilities[1].program);
        assert_ne!(card.abilities[1].program, card.abilities[2].program);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            source.oracle_text.unwrap()
        );
    }

    #[test]
    fn graveyard_copy_mechanic_uses_node_program_and_metadata() {
        use crate::oracle_node::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d15c",
            "name": "Copy Probe", "layout": "normal", "mana_cost": "{W}",
            "type_line": "Creature — Cat", "power": "1", "toughness": "1",
            "oracle_text": "Lifelink\nEmbalm {W}", "keywords": ["Lifelink", "Embalm"]
        }))
        .unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let node = result.unwrap();
        let old = compiler.compile(&source, &rules).unwrap();
        assert_eq!(node.card.keywords, old.card.keywords);
        assert_eq!(node.abilities.len(), old.abilities.len());
        for (actual, expected) in node.abilities.iter().zip(&old.abilities) {
            assert_eq!(actual.ordinal, expected.ordinal);
            assert_eq!(actual.program, expected.program);
            assert_eq!(actual.spec.activation, expected.spec.activation);
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let old_rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&old)).unwrap();
        let old_catalog = crate::build_catalog(vec![old], &old_rules).unwrap();
        assert_eq!(catalog.tokens, old_catalog.tokens);
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), "Lifelink\nEmbalm {W}");
    }

    #[test]
    fn face_bound_reminders_use_node_programs_and_metadata() {
        use crate::oracle_node::CompilePath;
        let cases = [
            serde_json::json!({
                "oracle_id": "d85ea576-a794-44bf-b405-1f1c49477409",
                "name": "Sacred Cat", "layout": "normal", "mana_cost": "{W}",
                "type_line": "Creature — Cat", "power": "1", "toughness": "1",
                "oracle_text": "Lifelink\nEmbalm {W} ({W}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a white Zombie Cat with no mana cost. Embalm only as a sorcery.)",
                "keywords": ["Lifelink", "Embalm"]
            }),
            serde_json::json!({
                "oracle_id": "38bfc0bc-66a6-4d9e-9186-5ccaef773014",
                "name": "Steadfast Sentinel", "layout": "normal", "mana_cost": "{3}{W}",
                "type_line": "Creature — Human Cleric", "power": "2", "toughness": "3",
                "oracle_text": "Vigilance\nEternalize {4}{W}{W} ({4}{W}{W}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a 4/4 black Zombie Human Cleric with no mana cost. Eternalize only as a sorcery.)",
                "keywords": ["Vigilance", "Eternalize"]
            }),
        ];
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for fixture in cases {
            let source: crate::CardSource = serde_json::from_value(fixture).unwrap();
            let (path, actual) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{}: {actual:?}", source.name);
            let actual = actual.unwrap();
            let legacy = compiler.compile(&source, &rules).unwrap();
            assert_eq!(
                actual.card.keywords, legacy.card.keywords,
                "{}",
                source.name
            );
            assert_eq!(
                actual.abilities.len(),
                legacy.abilities.len(),
                "{}",
                source.name
            );
            let a = actual.abilities.last().unwrap();
            let b = legacy.abilities.last().unwrap();
            assert_eq!(a.ordinal, b.ordinal, "{}", source.name);
            assert_eq!(a.program, b.program, "{}", source.name);
            assert_eq!(a.spec.activation, b.spec.activation, "{}", source.name);
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&actual)).unwrap();
            let catalog = crate::build_catalog(vec![actual], &linked).unwrap();
            let old_rules =
                crate::ruleset_for_cards(&rules, std::slice::from_ref(&legacy)).unwrap();
            let old_catalog = crate::build_catalog(vec![legacy], &old_rules).unwrap();
            assert_eq!(catalog.tokens, old_catalog.tokens, "{}", source.name);
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{}: {:?}", source.name, report.errors);
            let expected = crate::compiler_reminder::strip(source.oracle_text.as_ref().unwrap())
                .unwrap()
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                expected,
                "{}",
                source.name
            );
        }
    }

    #[test]
    fn transmute_face_bound_reminder_keeps_its_printed_origin() {
        use crate::oracle_node::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "46eefc72-2d9e-4389-8ae1-26d9ee472b5c",
            "name": "Tolaria West", "layout": "normal", "type_line": "Land",
            "oracle_text": "This land enters tapped.\n{T}: Add {U}.\nTransmute {1}{U}{U} ({1}{U}{U}, Discard this card: Search your library for a card with mana value 0, reveal it, put it into your hand, then shuffle. Transmute only as a sorcery.)",
            "keywords": ["Transmute"]
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, actual) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{actual:?}");
        let actual = actual.unwrap();
        let legacy = compiler.compile(&source, &rules).unwrap();
        assert_eq!(actual.card.keywords, legacy.card.keywords);
        let ability = actual
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "card_flow.transmute")
            .unwrap();
        let old = legacy
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "card_flow.transmute")
            .unwrap();
        assert_eq!(ability.ordinal, 2);
        assert_eq!(ability.program, old.program);
        assert_eq!(ability.spec.activation, old.spec.activation);
    }

    #[test]
    fn disjoint_ranges_join_only_across_attributed_reminders() {
        use oracle_ir_grammar::display::{DisplayNode, DisplayNodeKind, DisplaySpan, FaceTemplate};
        let path = AstPath(vec![PathStep::Index(0)]);
        let text = "First. (Note.) Second.";
        let mut template = FaceTemplate {
            format_version: 1,
            schema_version: 240,
            grammar: String::new(),
            text: text.into(),
            tokens: vec![],
            nodes: vec![
                DisplayNode {
                    path: path.clone(),
                    kind: DisplayNodeKind::Ability,
                    bytes: 0..6,
                },
                DisplayNode {
                    path: path.clone(),
                    kind: DisplayNodeKind::Ability,
                    bytes: 15..22,
                },
            ],
            spans: vec![DisplaySpan {
                bytes: 7..14,
                operands: vec![],
                enclosing_operands: vec![],
                article: None,
                role: DisplayRole::Reminder,
            }],
        };
        let node = joined_reminder_node(&template, &path).unwrap().unwrap();
        assert_eq!(
            attributed_or_reminder_range(&template, &path).unwrap(),
            Some(0..22)
        );
        assert_eq!(
            plain_text(&display(&node, "Probe").unwrap(), "Probe"),
            "First. Second."
        );
        template.spans.clear();
        assert!(joined_reminder_node(&template, &path).unwrap().is_none());
        assert!(attributed_or_reminder_range(&template, &path).is_err());
    }

    #[test]
    fn face_bound_reminder_disagreement_is_refused() {
        let text = "Lifelink\nEmbalm {W} ({2}, Exile this card from your graveyard: Create a token that's a copy of it, except it's a white Zombie Cat with no mana cost. Embalm only as a sorcery.)";
        assert!(attributed("Sacred Cat", "Creature — Cat", text).is_err());
    }

    #[test]
    fn scoped_range_after_a_nonkeyword_sibling() {
        for sibling in [
            "During your turn, this creature has first strike.",
            "{2}: This creature gets +1/+1 until end of turn.",
        ] {
            let text = format!(
                "Start your engines! (If you have no speed, it starts at 1. It increases once on each of your turns when an opponent loses life. Max speed is 4.)\n{sibling}\nMax speed — {{3}}, Exile this card from your graveyard: Draw a card."
            );
            let displays = attributed("Speed Test", "Creature — Human", &text).unwrap();
            assert_eq!(displays.len(), 3);
            assert_eq!(plain_text(&displays[1], "Speed Test"), sibling);
            assert_eq!(
                plain_text(&displays[2], "Speed Test"),
                text.lines().last().unwrap()
            );
        }
    }

    /// Attribute every ability of a single-face card through the bundled
    /// grammar.
    fn attributed(name: &str, type_line: &str, text: &str) -> Result<Vec<SourceDisplay>, String> {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d15a",
            "name": name,
            "layout": "normal",
            "mana_cost": "{R}",
            "type_line": type_line,
            "oracle_text": text,
        }))
        .expect("card source");
        let faces = super::super::super::source_faces(&source, crate::Layout::Normal)?;
        let grammar = crate::OracleGrammarCompiler::shared().expect("bundled grammar");
        let reading = grammar.read(&faces[0])?;
        attribute(
            &grammar.0,
            &faces[0],
            &reading,
            reading.card.abilities.len(),
        )
    }

    #[test]
    fn full_line_attribution_keeps_the_entry_restriction_and_its_neighbors() {
        let restriction = "Lands can't enter the battlefield.";
        let control = "Creatures can't attack.";
        for text in [
            restriction.to_owned(),
            format!("{restriction}\n{control}"),
            format!("{control}\n{restriction}"),
        ] {
            let displays = attributed("Restriction", "Enchantment", &text).unwrap();
            assert_eq!(displays.len(), text.lines().count());
            for (display, line) in displays.iter().zip(text.lines()) {
                assert_eq!(
                    plain_text(display, "Restriction").trim_end_matches('.'),
                    line.trim_end_matches('.')
                );
            }
        }
    }

    #[test]
    fn amplify_owns_its_reminder_when_followed_by_another_ability() {
        let displays=attributed("Test Beast","Creature — Zombie","Amplify 1 (As this creature enters, put a +1/+1 counter on it for each Zombie card you reveal in your hand.)\nTrample").unwrap();
        assert_eq!(displays.len(), 2);
        assert_eq!(plain_text(&displays[1], "Test Beast"), "Trample");
    }

    fn text(value: &str) -> SourceToken {
        SourceToken::Fixed(RulesTextToken::Text(value.to_owned()))
    }

    fn subtype(name: &str, form: DisplayWordForm, article: bool, spelled: &str) -> SourceToken {
        SourceToken::Subtype {
            name: name.to_owned(),
            form,
            article,
            text: spelled.to_owned(),
        }
    }

    #[test]
    fn a_color_word_keeps_its_negated_form() {
        let [display] = attributed(
            "Probe Doom",
            "Instant",
            "Destroy target nonblack creature. It can't be regenerated.",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            display.tokens,
            [
                text("Destroy target "),
                SourceToken::Fixed(RulesTextToken::Word(DisplayWord {
                    value: DisplayWordValue::Color(ManaColor::Black),
                    form: DisplayWordForm::Non,
                    article: false,
                    text: "nonblack".to_owned(),
                })),
                text(" creature. It can't be regenerated."),
            ]
        );
    }

    #[test]
    fn land_types_keep_their_number_and_walk_forms() {
        let [display] = attributed(
            "Probe Walk",
            "Instant",
            "Target creature gains islandwalk until end of turn. Destroy all Plains.",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            display.tokens,
            [
                text("Target creature gains "),
                subtype("Island", DisplayWordForm::Walk, false, "islandwalk"),
                text(" until end of turn. Destroy all "),
                subtype("Plains", DisplayWordForm::Plural, false, "Plains"),
                text("."),
            ]
        );
    }

    #[test]
    fn reminder_words_do_not_duplicate_the_landwalk_operand() {
        let [display] = attributed(
            "Probe Walk",
            "Creature — Goat",
            "Mountainwalk (This creature can't be blocked as long as defending player controls a Mountain.)",
        ).unwrap().try_into().unwrap();
        assert_eq!(
            display.tokens,
            [subtype(
                "Mountain",
                DisplayWordForm::Walk,
                false,
                "Mountainwalk"
            )]
        );
    }

    #[test]
    fn an_article_links_to_its_word_and_reminder_text_drops() {
        let [display] = attributed(
            "Probe Flood",
            "Sorcery",
            "Search your library for an Island card, put it onto the battlefield, then \
             shuffle. Scry 2. (Look at the top two cards of your library, then put any number \
             of them on the bottom and the rest on top in any order.)",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            display.tokens,
            [
                text("Search your library for an "),
                subtype("Island", DisplayWordForm::Singular, true, "Island"),
                text(" card, put it onto the battlefield, then shuffle. Scry 2."),
            ]
        );
        assert_eq!(
            plain_text(&display, "Probe Flood"),
            "Search your library for an Island card, put it onto the battlefield, then \
             shuffle. Scry 2."
        );
    }

    #[test]
    fn a_word_inside_a_protected_name_stays_text() {
        use oracle_ir_grammar::display::DisplaySpan;
        let source = "Search for a card named Goblin King.";
        let span = |bytes: std::ops::Range<usize>, role| DisplaySpan {
            bytes,
            operands: Vec::new(),
            enclosing_operands: Vec::new(),
            article: None,
            role,
        };
        let node = NodeTemplate {
            text: source.to_owned(),
            tokens: Vec::new(),
            spans: vec![
                span(24..35, DisplayRole::ProtectedName),
                span(
                    24..30,
                    DisplayRole::CreatureType {
                        value: "Goblin".to_owned(),
                        form: WordForm::Singular,
                    },
                ),
            ],
        };
        assert_eq!(
            display(&node, "Probe Tutor").unwrap().tokens,
            [text(source)]
        );
    }

    #[test]
    fn protected_short_and_full_names_may_share_a_start_but_not_cross() {
        use oracle_ir_grammar::display::DisplaySpan;
        let source = "Ayla, the Probe";
        let span = |bytes| DisplaySpan {
            bytes,
            operands: Vec::new(),
            enclosing_operands: Vec::new(),
            article: None,
            role: DisplayRole::ProtectedName,
        };
        for spans in [
            vec![span(0..4), span(0..source.len())],
            vec![span(0..source.len()), span(0..4)],
        ] {
            let mut node = NodeTemplate {
                text: source.to_owned(),
                tokens: Vec::new(),
                spans,
            };
            assert_eq!(display(&node, "Other").unwrap().tokens, [text(source)]);
            node.spans = vec![span(0..4), span(2..source.len())];
            assert!(display(&node, "Other").is_err());
        }
    }

    #[test]
    fn source_names_become_self_references_and_creature_types_words() {
        let [display] = attributed(
            "Ayla, the Probe",
            "Legendary Sorcery",
            "Ayla deals 2 damage to target Goblin.",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            display.tokens,
            [
                SourceToken::SelfName { short: true },
                text(" deals 2 damage to target "),
                subtype("Goblin", DisplayWordForm::Singular, false, "Goblin"),
                text("."),
            ]
        );
        let [display] = attributed(
            "Probe Bolt",
            "Instant",
            "Probe Bolt deals 3 damage to any target.",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert_eq!(
            display.tokens,
            [
                SourceToken::SelfName { short: false },
                text(" deals 3 damage to any target."),
            ]
        );
    }

    /// Vizier spells the replaceable words as Oracle Grammar spells them.
    #[test]
    fn replaceable_word_spellings_match_the_grammar_vocabulary() {
        use oracle_ir_grammar::display::{VocabularyKind, WordForm};
        use vizier_content_magic::{BasicLandType, DisplayWordForm, ManaColor};
        let forms = [
            (WordForm::Singular, DisplayWordForm::Singular),
            (WordForm::Plural, DisplayWordForm::Plural),
            (WordForm::Invariant, DisplayWordForm::Invariant),
            (WordForm::Non, DisplayWordForm::Non),
            (WordForm::Walk, DisplayWordForm::Walk),
        ];
        let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
        let mut checked = 0;
        for entry in grammar.0.display_vocabulary() {
            let spell: Box<dyn Fn(DisplayWordForm) -> Option<String>> = match entry.kind {
                VocabularyKind::Color => {
                    let color = ManaColor::ALL
                        .into_iter()
                        .find(|color| {
                            vizier_content_magic::color_name(*color)
                                == entry.value.to_ascii_lowercase()
                        })
                        .expect("a color");
                    Box::new(move |form| vizier_content_magic::color_spelling(color, form))
                }
                VocabularyKind::BasicLandType => {
                    let land = BasicLandType::ALL
                        .into_iter()
                        .find(|land| land.oracle_name() == entry.value)
                        .expect("a basic land type");
                    Box::new(move |form| vizier_content_magic::basic_land_type_spelling(land, form))
                }
                VocabularyKind::CreatureType => continue,
            };
            for (grammar_form, form) in forms {
                assert_eq!(
                    spell(form).as_deref(),
                    entry.spelling(grammar_form),
                    "{} {form:?}",
                    entry.value
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 10);
    }

    /// A text-changing effect respells a template's color word and land type,
    /// and the land type's linked article agrees with the new spelling.
    #[test]
    fn a_text_change_respells_display_words_and_their_articles() {
        use crate::{SourceDisplay, SourceToken};
        use vizier_content_magic::{
            BasicLandType, DisplayWord, DisplayWordForm, DisplayWordValue, ManaColor,
            RulesTextSubstitution, RulesTextToken,
        };
        let ruleset = crate::default_ruleset().expect("ruleset");
        let mut compiled = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(
                &serde_json::from_value(serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-00000000d15b",
                    "name": "Node Probe",
                    "layout": "normal",
                    "mana_cost": "{R}",
                    "type_line": "Instant",
                    "oracle_text": "Node Probe deals 3 damage to any target.",
                }))
                .expect("card source"),
                &ruleset,
            )
            .expect("compiles");
        let text = |value: &str| SourceToken::Fixed(RulesTextToken::Text(value.to_owned()));
        let land = |name: &str| SourceToken::Subtype {
            name: name.to_owned(),
            form: DisplayWordForm::Singular,
            article: true,
            text: name.to_owned(),
        };
        compiled.abilities[0].display = Some(SourceDisplay {
            tokens: vec![
                text("Destroy target "),
                SourceToken::Fixed(RulesTextToken::Word(DisplayWord {
                    value: DisplayWordValue::Color(ManaColor::Black),
                    form: DisplayWordForm::Non,
                    article: false,
                    text: "nonblack".to_owned(),
                })),
                text(" creature and an "),
                land("Island"),
                text(" or a "),
                land("Forest"),
                text("."),
            ],
        });
        // Retain the edited display as the card's source output.
        compiled.ability_sources =
            crate::compiler::input::AbilitySources::capture(&compiled.abilities, &compiled.tokens);
        let bytes = crate::artifact::encode_structured_fixture_artifact(vec![compiled], &ruleset)
            .expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("loads");
        let catalog = &pack.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        let renderer = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None);
        let current = |substitutions: &[RulesTextSubstitution]| {
            let report =
                renderer.render_current(card.name, &face.abilities, &card.keywords, substitutions);
            assert!(report.is_complete(), "{:?}", report.errors);
            report.plain_text(catalog).expect("text")
        };
        assert_eq!(
            current(&[]),
            "Destroy target nonblack creature and an Island or a Forest."
        );
        // Substitutions apply in order, so a changed word changes again.
        assert_eq!(
            current(&[
                RulesTextSubstitution::Color {
                    from: ManaColor::Black,
                    to: ManaColor::White,
                },
                RulesTextSubstitution::BasicLandType {
                    from: BasicLandType::Island,
                    to: BasicLandType::Forest,
                },
            ]),
            "Destroy target nonwhite creature and a Forest or a Forest."
        );
        assert_eq!(
            current(&[RulesTextSubstitution::BasicLandType {
                from: BasicLandType::Forest,
                to: BasicLandType::Island,
            }]),
            "Destroy target nonblack creature and an Island or an Island."
        );
    }
}
