//! Resolve overlapping grammar spans before assigning printed lines.
//! This pass changes only source displays. Each executable node has
//! already been lowered with its own subjects, targets and costs.

use super::{NodeAbility, SourceDisplay, SourceFace, chapters, display};
use crate::gather::Gather as _;
use std::ops::Range;

pub(super) fn align(
    face: &SourceFace,
    abilities: &[NodeAbility],
    lines: &[String],
    displays: &mut [SourceDisplay],
    ranges: &mut [Option<Range<usize>>],
    permissions: &[Option<usize>],
) {
    if ranges.len() < 2 || ranges.len() != displays.len() || abilities.len() != ranges.len() {
        return;
    }
    let mut offset = 0;
    let spans: Vec<_> = face
        .text
        .lines()
        .map(|line| {
            let start = offset;
            offset += line.len() + 1;
            start..start + line.len()
        })
        .collect();
    if spans.len() != lines.len() {
        return;
    }
    // A casting permission and its linked procedure can share the
    // complete range of their two lines, including a cost reminder.
    // Partition only the identical pair proved by the declaration binder.
    if displays.len() == lines.len() && permissions.len() == lines.len() {
        for (index, linked) in permissions.iter().enumerate() {
            let Some(owner) = *linked else {
                continue;
            };
            if index.abs_diff(owner) != 1 || owner >= lines.len() {
                continue;
            }
            let first = index.min(owner);
            let last = index.max(owner);
            let shared = spans[first].start..spans[last].end;
            if ranges[first].as_ref() == Some(&shared)
                && ranges[last].as_ref() == Some(&shared)
                && displays[first] == displays[last]
                && let Ok([left, right]) =
                    <[_; 2]>::try_from(chapters::split(displays[first].tokens.clone()))
                && display::plain_text(&left, &face.name) == lines[first]
                && display::plain_text(&right, &face.name) == lines[last]
            {
                displays[first] = left;
                displays[last] = right;
                ranges[first] = Some(spans[first].clone());
                ranges[last] = Some(spans[last].clone());
            }
        }
    }
    // A node can also own complete adjacent lines on which it depends.
    // Partition only a contiguous run of exact line spans containing
    // this ordinal. Each other line must have its own proven owner.
    let full = 0..face.text.len();
    if displays.len() == lines.len()
        && lines.len() > 1
        && ranges
            .iter()
            .zip(&spans)
            .any(|(range, span)| range.as_ref() == Some(span))
        && ranges.iter().zip(&spans).any(|(range, span)| {
            range
                .as_ref()
                .is_some_and(|r| r.start <= span.start && r.end >= span.end && r != span)
        })
        && let Some(parts) = partition(face, lines, &spans, displays, ranges)
    {
        for (i, part) in parts.into_iter().enumerate() {
            displays[i] = part;
            ranges[i] = Some(spans[i].clone());
        }
        return;
    }
    // A chapter group follows a separately lowered declaration. Preserve
    // the full remainder for the chapter-symbol and body-count checks.
    if let [_, NodeAbility::Group(group)] = abilities
        && group.kind == crate::oracle_node::GroupKind::Chapters
        && lines.len() > 1
        && ranges.iter().all(|range| range.as_ref() == Some(&full))
        && displays[0] == displays[1]
    {
        let mut parts = chapters::split(displays[0].tokens.clone());
        if parts.len() == lines.len()
            && parts
                .iter()
                .zip(lines)
                .all(|(part, line)| display::plain_text(part, &face.name) == *line)
        {
            displays[0] = parts.remove(0);
            let mut tokens = parts.remove(0).tokens;
            for part in parts {
                crate::catalog_builder::display::push_text("\n", &mut tokens);
                tokens.extend(part.tokens);
            }
            displays[1] = SourceDisplay { tokens };
            ranges[0] = Some(spans[0].clone());
            ranges[1] = Some(spans[1].start..full.end);
        }
        return;
    }
    // A line can name several subjects or zones. A subspan names only
    // one of them. Give neighboring clauses the same display only when
    // a complete attributed line encloses each of their source ranges.
    for (line, span) in lines.iter().zip(&spans) {
        let Some(owner) = ranges.iter().position(|range| range.as_ref() == Some(span)) else {
            continue;
        };
        if display::plain_text(&displays[owner], &face.name) != *line {
            continue;
        }
        let end = ranges.len();
        let mut share = |index: usize| -> bool {
            let Some(part) = &ranges[index] else {
                return false;
            };
            if !same_kind(&abilities[index], &abilities[owner])
                || part.start < span.start
                || part.end > span.end
                || part.is_empty()
            {
                return false;
            }
            if part == span {
                if displays[index] != displays[owner] {
                    return false;
                }
                return true;
            }
            let Some(text) = face.text.get(part.clone()) else {
                return false;
            };
            let Ok(stripped) = crate::compiler_reminder::strip(text) else {
                return false;
            };
            let clause = display::plain_text(&displays[index], &face.name);
            if clause.is_empty() || clause != stripped.trim() {
                return false;
            }
            displays[index] = displays[owner].clone();
            ranges[index] = Some(span.clone());
            true
        };
        for index in (0..owner).rev() {
            if !share(index) {
                break;
            }
        }
        for index in owner + 1..end {
            if !share(index) {
                break;
            }
        }
    }
}

fn partition(
    face: &SourceFace,
    lines: &[String],
    spans: &[Range<usize>],
    displays: &[SourceDisplay],
    ranges: &[Option<Range<usize>>],
) -> Option<Vec<SourceDisplay>> {
    ranges
        .iter()
        .zip(displays)
        .enumerate()
        .map(|(i, (range, display))| {
            let range = range.as_ref()?;
            let first = spans.iter().position(|s| s.start == range.start)?;
            let last = spans.iter().position(|s| s.end == range.end)?;
            if !(first..=last).contains(&i) {
                return None;
            }
            let mut parts = chapters::split(display.tokens.clone());
            if parts.len() != last - first + 1
                || !parts
                    .iter()
                    .zip(&lines[first..=last])
                    .all(|(part, line)| display::plain_text(part, &face.name) == *line)
            {
                return None;
            }
            Some(parts.remove(i - first))
        })
        .gather()
}

fn same_kind(left: &NodeAbility, right: &NodeAbility) -> bool {
    matches!(
        (left, right),
        (NodeAbility::Static(_), NodeAbility::Static(_))
            | (NodeAbility::Activated(_), NodeAbility::Activated(_))
            | (NodeAbility::Triggered(_), NodeAbility::Triggered(_))
    )
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};

    fn compile(
        name: &str,
        kind: &str,
        mana: &str,
        text: &str,
        keywords: &[&str],
    ) -> Vec<crate::CompiledAbility> {
        let mut input = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000ac15",
            "name":name,"type_line":kind,"mana_cost":mana,"oracle_text":text,
            "keywords":keywords,"layout":"normal"
        });
        if kind.contains("Creature") {
            input["power"] = "3".into();
            input["toughness"] = "4".into();
        }
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) =
            grammar.compile_with_path(&serde_json::from_value(input).unwrap(), &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let abilities = card.abilities.clone();
        crate::build_catalog(vec![card], &linked).unwrap();
        abilities
    }

    #[test]
    fn attribution_paired_triggers() {
        let a = compile(
            "Prized Statue",
            "Artifact",
            "{2}",
            "When this artifact enters or is put into a graveyard from the battlefield, create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")",
            &["Treasure"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 0]
        );
        assert_eq!(a[0].source, a[1].source);
    }

    #[test]
    fn attribution_chapter_prefix() {
        let a = compile(
            "The Weatherseed Treaty",
            "Enchantment — Saga",
            "{2}{G}",
            "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\nI — Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\nII — Create a 1/1 green Saproling creature token.\nIII — Domain — Target creature you control gets +X/+X and gains trample until end of turn, where X is the number of basic land types among lands you control.",
            &["Read Ahead", "Domain"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn attribution_dependent_rule() {
        let a = compile(
            "Radha, Heart of Keld",
            "Legendary Creature — Elf Warrior",
            "{1}{R}{G}",
            "During your turn, Radha has first strike.\nYou may look at the top card of your library any time, and you may play lands from the top of your library.\n{4}{R}{G}: Radha gets +X/+X until end of turn, where X is the number of lands you control.",
            &[],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    #[test]
    fn attribution_zone_split() {
        let a = compile(
            "Skyblade's Boon",
            "Enchantment — Aura",
            "{1}{W}",
            "Enchant creature\nEnchanted creature gets +1/+1 and has flying.\n{2}{W}: Return Skyblade's Boon to its owner's hand. Activate only if Skyblade's Boon is on the battlefield or in your graveyard.",
            &["Enchant"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1, 2, 2]
        );
        assert_eq!(a[2].source, a[3].source);
    }

    #[test]
    fn attribution_shared_subjects() {
        let a = compile(
            "Shalai, Voice of Plenty",
            "Legendary Creature — Angel",
            "{3}{W}",
            "Flying\nYou, planeswalkers you control, and other creatures you control have hexproof.\n{4}{G}{G}: Put a +1/+1 counter on each creature you control.",
            &["Flying"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [1, 1, 1, 2]
        );
        assert_eq!(a[0].source, a[1].source);
        assert_eq!(a[1].source, a[2].source);
    }

    #[test]
    fn attribution_independent_lines() {
        let a = compile(
            "Coalition Flag",
            "Enchantment — Aura",
            "{W}",
            "Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able.",
            &["Enchant"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    #[test]
    fn attribution_presented_spell() {
        let a = compile(
            "Rime Chill",
            "Instant",
            "{6}{U}",
            "Vivid — This spell costs {1} less to cast for each color among permanents you control.\nTap up to two target creatures. Put a stun counter on each of them. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nDraw a card.",
            &["Vivid"],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(
            a[1].source,
            "Tap up to two target creatures. Put a stun counter on each of them.\nDraw a card."
        );
    }

    #[test]
    fn attribution_public_top() {
        let a = compile(
            "Benjamin Sisko, Besieged",
            "Legendary Creature — Human Officer",
            "{4}{G}{G}",
            "Play with the top card of your library revealed.\nYou may play lands and cast creature spells from the top of your library.",
            &[],
        );
        assert_eq!(
            a.iter().map(|ability| ability.ordinal).collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(a.len(), 2);
        assert_eq!(
            decode_static_library_top_permission(&a[0].program).unwrap(),
            StaticLibraryTopPermission::Reveal
        );
        assert!(
            matches!(decode_static_library_top_permission(&a[1].program).unwrap(),StaticLibraryTopPermission::PlayTypes{look:false,types} if types == u32::from(vizier_content_magic::PermanentType::Creature.runtime_bit() | vizier_content_magic::PermanentType::Land.runtime_bit()))
        );
    }
}
