//! Bind chapter and Class source spans to the numbered events and levels in the AST.
//! A shared printed line can only combine equal lowered bodies (CR 714.2c).
use super::{
    FaceRefusal, NodeAbility, NodeLine, RulesTextToken, SourceDisplay, SourceToken, display,
};
use crate::TriggerEventKind;
use crate::oracle_node::{GroupKind, NodeGroup, NodePart, PartRole};

pub(super) fn bind(lines: &mut [NodeLine], saga: bool, name: &str) -> Result<(), FaceRefusal> {
    let mut found = false;
    for line in lines {
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if group.kind != GroupKind::Chapters {
            continue;
        }
        if !saga || found {
            return Err(FaceRefusal::Declaration);
        }
        found = true;
        let mut parts = std::mem::take(&mut group.parts).into_iter();
        let displays = split_chapters(std::mem::take(&mut line.display.tokens), name)?;
        let mut rows = Vec::with_capacity(displays.len());
        for (offset, display) in displays.into_iter().enumerate() {
            let source = display::plain_text(&display, name);
            let (symbols, _) =
                crate::compiler_saga::chapter_line(&source).ok_or(FaceRefusal::PrintedLine)?;
            let ability = shared_line(symbols, &mut parts).ok_or(FaceRefusal::PrintedLine)?;
            rows.push(NodeLine {
                ability,
                line: line.line + offset,
                source,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
        }
        if parts.next().is_some() {
            return Err(FaceRefusal::UnconsumedText);
        }
        let mut rows = rows.into_iter();
        *line = rows.next().ok_or(FaceRefusal::MissingLine)?;
        line.following_lines.extend(rows);
    }
    if found != saga {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// A modal chapter owns its bullet lines as part of the chapter display.
fn split_chapters(tokens: Vec<SourceToken>, name: &str) -> Result<Vec<SourceDisplay>, FaceRefusal> {
    let mut chapters: Vec<SourceDisplay> = Vec::new();
    for display in split(tokens) {
        if display::plain_text(&display, name)
            .trim_start()
            .starts_with('•')
        {
            let chapter = chapters.last_mut().ok_or(FaceRefusal::PrintedLine)?;
            chapter
                .tokens
                .push(SourceToken::Fixed(RulesTextToken::Text("\n".into())));
            chapter.tokens.extend(display.tokens);
        } else {
            chapters.push(display);
        }
    }
    Ok(chapters)
}

fn shared_line(symbols: u32, parts: &mut impl Iterator<Item = NodePart>) -> Option<NodeAbility> {
    let mut numbers = (1..=u32::BITS).filter(|n| symbols & (1 << (n - 1)) != 0);
    let NodeAbility::Triggered(mut first) = parts.next()?.ability else {
        return None;
    };
    let event = first.trigger.spec.event;
    if event != TriggerEventKind::SagaChapter(numbers.next()?) {
        return None;
    }
    let mut additional = Vec::new();
    for number in numbers {
        let NodeAbility::Triggered(mut next) = parts.next()?.ability else {
            return None;
        };
        let actual = std::mem::replace(&mut next.trigger.spec.event, event);
        if actual != TriggerEventKind::SagaChapter(number) || next != first {
            return None;
        }
        additional.push(actual);
    }
    first.trigger.spec.additional_events = additional;
    Some(NodeAbility::Triggered(first))
}

/// The printed ability address counts both clauses even when the parser
/// groups the two entry instructions into a single replacement. Preserve
/// their separate positions, including the positions of later activations.
pub(super) fn bind_entry_clauses(lines: &mut [NodeLine], name: &str) -> Result<(), FaceRefusal> {
    let mut extra = 0;
    for line in lines {
        line.line += extra;
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if group.kind != GroupKind::EntryClauses {
            continue;
        }
        let [tap, choose] = std::mem::take(&mut group.parts)
            .try_into()
            .map_err(|_: Vec<_>| FaceRefusal::Declaration)?;
        let (first, second) = crate::compiler_chosen_player::split_tapped_entry(&line.source)
            .ok_or(FaceRefusal::PrintedLine)?;
        // Only move the clause separator. Keep attributed name and color tokens.
        for token in &mut line.display.tokens {
            if let SourceToken::Fixed(RulesTextToken::Text(text)) = token
                && let Some(boundary) = text.find(". ")
            {
                text.replace_range(boundary + 1..boundary + 2, "\n");
                break;
            }
        }
        let [head, tail] = split(std::mem::take(&mut line.display.tokens))
            .try_into()
            .map_err(|_: Vec<_>| FaceRefusal::PrintedLine)?;
        if display::plain_text(&head, name) != first || display::plain_text(&tail, name) != second {
            return Err(FaceRefusal::PrintedLine);
        }
        line.following_lines.push(NodeLine {
            ability: choose.ability,
            line: line.line + 1,
            source: second.to_owned(),
            display: tail,
            companion_of: None,
            following_lines: Vec::new(),
        });
        line.display = head;
        line.ability = tap.ability;
        line.source.truncate(first.len());
        extra += 1;
    }
    Ok(())
}

/// Keep symbols, subtypes and source-name tokens on their attributed line.
pub(super) fn split(tokens: Vec<SourceToken>) -> Vec<SourceDisplay> {
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for token in tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            for (i, part) in text.split('\n').enumerate() {
                if i != 0 {
                    lines.push(SourceDisplay {
                        tokens: std::mem::take(&mut current),
                    });
                }
                if !part.is_empty() {
                    current.push(SourceToken::Fixed(RulesTextToken::Text(part.to_owned())));
                }
            }
        } else {
            current.push(token);
        }
    }
    lines.push(SourceDisplay { tokens: current });
    lines
}

/// Preserve one attributed clause per activation and per granted ability.
/// The number and cost are supplied by the Class node. A display only
/// confirms that its bar is the one at this position (CR 716.2).
pub(super) fn bind_class(
    lines: &mut [NodeLine],
    class: bool,
    name: &str,
) -> Result<(), FaceRefusal> {
    let mut found = false;
    for line in lines {
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if group.kind != GroupKind::Class {
            continue;
        }
        if !class || found {
            return Err(FaceRefusal::Declaration);
        }
        found = true;
        let displays = split(std::mem::take(&mut line.display.tokens));
        if displays.len() != group.parts.len() {
            group
                .join_rules_by_sentence(displays.len())
                .ok_or(FaceRefusal::PrintedLine)?;
        }
        let mut rows = Vec::with_capacity(displays.len());
        let mut current = 1_u32;
        for (offset, (part, display)) in std::mem::take(&mut group.parts)
            .into_iter()
            .zip(displays)
            .enumerate()
        {
            let source = display::plain_text(&display, name);
            let ability = if part.role == PartRole::Printed {
                let NodeAbility::Activated(upgrade) = &part.ability else {
                    return Err(FaceRefusal::Declaration);
                };
                let cost = upgrade
                    .activation
                    .mana_cost
                    .as_ref()
                    .ok_or(FaceRefusal::Declaration)?;
                let mana = if cost.symbols.is_empty() {
                    "{0}".to_owned()
                } else {
                    cost.symbols.iter().map(crate::mana_symbol_text).collect()
                };
                current += 1;
                if source != format!("{mana}: Level {current}") {
                    return Err(FaceRefusal::PrintedLine);
                }
                part.ability
            } else if part.role == PartRole::ClassLevel(current) {
                NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Class,
                    keyword: "",
                    listed: false,
                    parts: vec![part],
                    declaration: None,
                    catalog: None,
                }))
            } else {
                return Err(FaceRefusal::Declaration);
            };
            rows.push(NodeLine {
                ability,
                line: line.line + offset,
                source,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
        }
        let mut rows = rows.into_iter();
        *line = rows.next().ok_or(FaceRefusal::MissingLine)?;
        line.following_lines.extend(rows);
    }
    if found != class {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// A Mystery node owns both printed clauses. Keep each clause and its
/// token annotations on its own ordinal, including the Solved label.
pub(super) fn bind_case(lines: &mut [NodeLine], case: bool, name: &str) -> Result<(), FaceRefusal> {
    let mut found = false;
    for line in lines {
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if group.kind != GroupKind::Case {
            continue;
        }
        if !case || found {
            return Err(FaceRefusal::Declaration);
        }
        found = true;
        let [solve, solved] = <[_; 2]>::try_from(split(std::mem::take(&mut line.display.tokens)))
            .map_err(|_| FaceRefusal::PrintedLine)?;
        let first = display::plain_text(&solve, name);
        let second = display::plain_text(&solved, name);
        if !first.starts_with("To solve — ") || !second.starts_with("Solved — ") {
            return Err(FaceRefusal::PrintedLine);
        }
        let solved_parts = group.parts.split_off(1);
        line.following_lines.push(NodeLine {
            ability: NodeAbility::Group(Box::new(NodeGroup {
                parts: solved_parts,
                kind: GroupKind::Case,
                keyword: "",
                listed: false,
                declaration: None,
                catalog: None,
            })),
            line: line.line + 1,
            source: second,
            display: solved,
            companion_of: None,
            following_lines: Vec::new(),
        });
        line.source = first;
        line.display = solve;
    }
    if case != found {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// The AST can coalesce player rules in the same subject scope. Assign
/// one lowered right per printed line or use a compatible joint permission.
pub(super) fn bind_player_rules(lines: &mut [NodeLine], name: &str) -> Result<(), FaceRefusal> {
    for line in lines {
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if !matches!(group.kind, GroupKind::PlayerRules { .. }) {
            continue;
        }
        if !line.source.contains('\n') {
            line.ability = group.joined_player_rule().ok_or(FaceRefusal::PrintedLine)?;
            continue;
        }
        let displays = split(std::mem::take(&mut line.display.tokens));
        // A sentence about the top card can head the group. Else the
        // rules are joined sentence by sentence below.
        if displays.len() == 2 && group.parts.len() > 2 {
            group.split_visibility_line(&display::plain_text(&displays[0], name));
        }
        if displays.len() != group.parts.len() {
            group
                .join_rules_by_sentence(displays.len())
                .ok_or(FaceRefusal::PrintedLine)?;
        }
        let mut rows = Vec::with_capacity(displays.len());
        for (offset, (part, display)) in std::mem::take(&mut group.parts)
            .into_iter()
            .zip(displays)
            .enumerate()
        {
            let source = display::plain_text(&display, name);
            if source.is_empty() {
                return Err(FaceRefusal::PrintedLine);
            }
            // A part with a condition keeps its group, which carries it.
            let ability = if part.condition.is_some() {
                NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Mechanic,
                    keyword: "",
                    listed: false,
                    declaration: None,
                    parts: vec![part],
                    catalog: None,
                }))
            } else {
                part.ability
            };
            rows.push(NodeLine {
                ability,
                line: line.line + offset,
                source,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
        }
        let mut rows = rows.into_iter();
        *line = rows.next().ok_or(FaceRefusal::MissingLine)?;
        line.following_lines.extend(rows);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_bullets_stay_with_their_chapter() {
        let text = |value: &str| SourceToken::Fixed(RulesTextToken::Text(value.into()));
        let rows = split_chapters(
            vec![text(
                "I — Choose one —\n• First mode.\n• Second mode.\nII — Draw a card.",
            )],
            "Probe",
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            display::plain_text(&rows[0], "Probe"),
            "I — Choose one —\n• First mode.\n• Second mode."
        );
        assert_eq!(display::plain_text(&rows[1], "Probe"), "II — Draw a card.");
        assert!(split_chapters(vec![text("• Orphan mode.")], "Probe").is_err());
    }
}
