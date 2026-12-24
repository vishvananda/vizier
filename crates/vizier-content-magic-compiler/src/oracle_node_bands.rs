//! Confirm the printed level headers against the typed counter ranges.
use super::{
    FaceRefusal, Layout, NodeAbility, NodeLine, RulesTextToken, SourceToken, chapters, display,
};
use crate::oracle_node::{GroupKind, NodeGroup, PartRole};

pub(super) fn bind(lines: &mut [NodeLine], layout: Layout, name: &str) -> Result<(), FaceRefusal> {
    let mut found = false;
    for line in lines {
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if group.kind != GroupKind::Leveler {
            continue;
        }
        if found || !matches!(layout, Layout::Normal | Layout::Leveler) {
            return Err(FaceRefusal::Declaration);
        }
        found = true;
        let mut rows = Vec::new();
        let mut displays = chapters::split(std::mem::take(&mut line.display.tokens))
            .into_iter()
            .enumerate();
        for part in std::mem::take(&mut group.parts) {
            let (mut offset, mut display) = displays.next().ok_or(FaceRefusal::MissingLine)?;
            let text = display::plain_text(&display, name);
            if let PartRole::LevelBand {
                minimum,
                maximum,
                stats: Some((power, toughness)),
            } = part.role
            {
                if crate::compiler_leveler::symbol(&text) != Some((minimum, maximum)) {
                    return Err(FaceRefusal::PrintedLine);
                }
                let (position, stats) = displays.next().ok_or(FaceRefusal::MissingLine)?;
                if display::plain_text(&stats, name) != format!("{power}/{toughness}") {
                    return Err(FaceRefusal::PrintedLine);
                }
                display
                    .tokens
                    .push(SourceToken::Fixed(RulesTextToken::Text("\n".to_owned())));
                display.tokens.extend(stats.tokens);
                offset = position;
            } else if part.role == PartRole::Printed {
                let NodeAbility::Activated(up) = &part.ability else {
                    return Err(FaceRefusal::Declaration);
                };
                let cost = up
                    .activation
                    .mana_cost
                    .as_ref()
                    .ok_or(FaceRefusal::Declaration)?;
                let mana = if cost.symbols.is_empty() {
                    "{0}".to_owned()
                } else {
                    cost.symbols.iter().map(crate::mana_symbol_text).collect()
                };
                if text.trim_end() != format!("Level up {mana}") {
                    return Err(FaceRefusal::PrintedLine);
                }
            }
            rows.push(NodeLine {
                ability: NodeAbility::Group(Box::new(NodeGroup {
                    kind: GroupKind::Leveler,
                    keyword: "",
                    listed: false,
                    declaration: None,
                    parts: vec![part],
                    catalog: None,
                })),
                line: line.line + offset,
                source: display::plain_text(&display, name),
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
        }
        if displays.next().is_some() {
            return Err(FaceRefusal::UnconsumedText);
        }
        let mut rows = rows.into_iter();
        *line = rows.next().ok_or(FaceRefusal::MissingLine)?;
        line.following_lines.extend(rows);
    }
    if !found && layout == Layout::Leveler {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// Bind each symbol to the declared Station face. Only the last symbol
/// can own its printed stat box (CR 721.2). No other ability reads it.
pub(super) fn bind_station(
    lines: &mut [NodeLine],
    layout: Layout,
    face: &crate::source::NormalizedFace,
) -> Result<(), FaceRefusal> {
    let mut declaration = false;
    let mut thresholds = Vec::new();
    let mut box_stats = None;
    for line in lines {
        let NodeAbility::Group(group) = &line.ability else {
            continue;
        };
        if group.kind == GroupKind::Station {
            let types = &face.type_line;
            if declaration
                || layout != Layout::Normal
                || !(types.card_types.iter().any(|kind| kind == "Artifact")
                    || (types.card_types.iter().any(|kind| kind == "Land")
                        && types.subtypes.iter().any(|kind| kind == "Planet")))
            {
                return Err(FaceRefusal::Declaration);
            }
            declaration = true;
        }
        if let GroupKind::StationSymbol { minimum, stats } = group.kind {
            // The box can stand on either symbol, but the card has one
            // (rule 721.2b). Each symbol gates its own abilities.
            if !declaration
                || (box_stats.is_some() && stats.is_some())
                || thresholds.len() >= 2
                || thresholds.last().is_some_and(|last| *last >= minimum)
            {
                return Err(FaceRefusal::Declaration);
            }
            if crate::compiler_station::symbol(&line.source).map(|(number, _)| number)
                != Some(minimum)
            {
                return Err(FaceRefusal::PrintedLine);
            }
            thresholds.push(minimum);
            box_stats = box_stats.or(stats);
            station_rows(line, &face.name)?;
        }
    }
    if declaration {
        let printed = match (face.power.as_deref(), face.toughness.as_deref()) {
            (None, None) => None,
            (Some(p), Some(t)) => Some((
                p.parse().map_err(|_| FaceRefusal::Declaration)?,
                t.parse().map_err(|_| FaceRefusal::Declaration)?,
            )),
            _ => return Err(FaceRefusal::Declaration),
        };
        if thresholds.is_empty() || box_stats != printed {
            return Err(FaceRefusal::Declaration);
        }
    }
    Ok(())
}

/// Striation grants and stats are conditional. A separate keyword on
/// the face will be registered when its own printed line is bound.
pub(super) fn station_metadata(card: &mut crate::NormalizedCard, index: usize, lines: &[NodeLine]) {
    for line in lines
        .iter()
        .flat_map(|head| std::iter::once(head).chain(&head.following_lines))
    {
        let NodeAbility::Group(group) = &line.ability else {
            continue;
        };
        if let GroupKind::StationSymbol { .. } = group.kind {
            card.faces[index].power = None;
            card.faces[index].toughness = None;
            for part in &group.parts {
                if let NodeAbility::Static(node) = &part.ability
                    && let Some(axis) = &node.contribution
                {
                    card.keywords.retain(|name| {
                        !axis
                            .keywords
                            .iter()
                            .any(|word| name.eq_ignore_ascii_case(word.oracle_name()))
                    });
                }
            }
        }
    }
}

/// The animation shares its printed symbol. One row of keyword grants,
/// one static contribution or one grant and its companion own each
/// remaining line, keeping distinct ordinals for successive grants.
fn station_rows(line: &mut NodeLine, name: &str) -> Result<(), FaceRefusal> {
    let NodeAbility::Group(group) = &mut line.ability else {
        return Err(FaceRefusal::Declaration);
    };
    let kind = group.kind;
    let GroupKind::StationSymbol { stats, .. } = kind else {
        return Err(FaceRefusal::Declaration);
    };
    let mut parts = std::mem::take(&mut group.parts).into_iter();
    let mut rows = Vec::new();
    let displays = chapters::split(std::mem::take(&mut line.display.tokens));
    for (offset, display) in displays.into_iter().enumerate() {
        let mut row = Vec::new();
        if offset == 0 && stats.is_some() {
            row.push(parts.next().ok_or(FaceRefusal::MissingLine)?);
        }
        if let Some(part) = parts.next() {
            let grant = part.role == PartRole::SourceGrant;
            row.push(part);
            if grant {
                // A rendered grant must visit the companion, including
                // its event captures. Only the first row owns a symbol.
                for axis in &mut row {
                    axis.mechanic_id = Some(if offset == 0 {
                        "station.grant"
                    } else {
                        "station.continuation.grant"
                    });
                }
                row.push(
                    parts
                        .next()
                        .filter(|part| part.role == PartRole::SourceCompanion)
                        .ok_or(FaceRefusal::Declaration)?,
                );
            }
        }
        if row.is_empty() {
            return Err(FaceRefusal::UnconsumedText);
        }
        rows.push(NodeLine {
            ability: NodeAbility::Group(Box::new(NodeGroup {
                kind,
                keyword: "",
                listed: false,
                declaration: None,
                parts: row,
                catalog: None,
            })),
            line: line.line + offset,
            source: display::plain_text(&display, name),
            display,
            companion_of: None,
            following_lines: Vec::new(),
        });
    }
    if parts.next().is_some() {
        return Err(FaceRefusal::MissingLine);
    }
    let mut rows = rows.into_iter();
    *line = rows.next().ok_or(FaceRefusal::MissingLine)?;
    line.following_lines.extend(rows);
    Ok(())
}

/// Match each typed declaration against the physical clauses below it.
/// Different Backup instances can grant overlapping sets of abilities.
pub(super) fn bind_backup(lines: &mut [NodeLine]) -> Result<(), FaceRefusal> {
    use crate::oracle_node::NodeDeclaration;
    let mut tail = lines;
    while let Some((line, rest)) = tail.split_first_mut() {
        tail = rest;
        let NodeAbility::Group(group) = &mut line.ability else {
            continue;
        };
        if !matches!(group.declaration, Some(NodeDeclaration::Backup { .. })) {
            continue;
        }
        let Some(NodeDeclaration::Backup {
            abilities: expected,
            ..
        }) = group.declaration.take()
        else {
            return Err(FaceRefusal::Declaration);
        };
        let [entry] = group.parts.as_mut_slice() else {
            return Err(FaceRefusal::Declaration);
        };
        let NodeAbility::Triggered(trigger) = &mut entry.ability else {
            return Err(FaceRefusal::Declaration);
        };
        let mut below = tail.iter().filter(|row| {
            !matches!(&row.ability, NodeAbility::Group(other) if matches!(other.declaration, Some(NodeDeclaration::Backup { .. })))
        });
        for declaration in expected {
            let row = below.next().ok_or(FaceRefusal::MissingLine)?;
            if row.ability != declaration
                || row.line <= line.line
                || !row.following_lines.is_empty()
                || row.companion_of.is_some()
            {
                return Err(FaceRefusal::Declaration);
            }
            if !matches!(declaration, NodeAbility::Keyword(_)) {
                let ordinal = u32::try_from(row.line).map_err(|_| FaceRefusal::Declaration)?;
                trigger.body.continuous.push(
                    crate::compiler_ability_grant::independent_contribution(ordinal),
                );
            }
        }
        if below.next().is_some() {
            return Err(FaceRefusal::Declaration);
        }
    }
    Ok(())
}
