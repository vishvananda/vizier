//! One display line for each quality of a hexproof line.

use super::{HexproofKind, chapters, display};
use crate::{SourceDisplay, SourceToken};
use vizier_content_magic::RulesTextToken;

pub(super) fn hexproof_kind(ability: &oracle_ir_grammar::model::ir::Ability) -> HexproofKind {
    use oracle_ir_grammar::model::ir::{Ability, Keyword};
    let mut ability = ability;
    while let Ability::WithPresentation { ability: inner, .. }
    | Ability::Scoped { ability: inner, .. } = ability
    {
        ability = inner.as_ref();
    }
    let Ability::Keyword(keyword) = ability else {
        return HexproofKind::Other;
    };
    let mut keyword = keyword;
    while let Keyword::WithReminder { keyword: inner, .. } = keyword {
        keyword = inner.as_ref();
    }
    if matches!(keyword, Keyword::Hexproof) {
        HexproofKind::Plain
    } else if matches!(keyword, Keyword::HexproofFrom(_)) {
        HexproofKind::Qualified
    } else {
        HexproofKind::Other
    }
}

pub(super) fn split_hexproof_displays(
    kinds: &[HexproofKind],
    lines: &[String],
    name: &str,
    displays: &mut [SourceDisplay],
    ranges: &[Option<std::ops::Range<usize>>],
) {
    // A plain and qualified keyword can both own the same two-line span.
    if kinds == [HexproofKind::Plain, HexproofKind::Qualified]
        && lines.len() == 2
        && displays.len() == 2
        && ranges.len() == 2
        && ranges[0].is_some()
        && ranges[0] == ranges[1]
        && displays[0] == displays[1]
        && let Ok([first, second]) = <[_; 2]>::try_from(chapters::split(displays[0].tokens.clone()))
        && display::plain_text(&first, name) == lines[0]
        && display::plain_text(&second, name) == lines[1]
    {
        displays[0] = first;
        displays[1] = second;
    }
    for (index, pair) in kinds.windows(2).enumerate() {
        if pair != [HexproofKind::Qualified, HexproofKind::Qualified]
            || displays[index] != displays[index + 1]
        {
            continue;
        }
        let tokens = &mut displays[index + 1].tokens;
        if let [
            ..,
            SourceToken::Fixed(RulesTextToken::Text(prefix)),
            word @ SourceToken::Fixed(RulesTextToken::Word(_)),
        ] = tokens.as_slice()
            && prefix == " and from "
        {
            *tokens = vec![
                SourceToken::Fixed(RulesTextToken::Text(prefix.trim_start().to_owned())),
                word.clone(),
            ];
        }
    }
}
