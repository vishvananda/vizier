//! The keywords that an effect or a token gives as more than a marker:
//! prowess, flanking and ward are triggered abilities (rules 702.108, 702.25
//! and 702.21), and protection from colors names its colors (rule 702.16).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{GrantedKeyword, ManaColor};

use super::super::attachment::GrantedAbility;
use super::super::context::Lowering;
use super::super::group::NodePart;
use super::super::vocabulary;

/// The keyword without its reminder text.
fn intrinsic(mut keyword: &ir::Keyword) -> &ir::Keyword {
    while let ir::Keyword::WithReminder {
        keyword: nested, ..
    } = keyword
    {
        keyword = nested;
    }
    keyword
}

/// The ability a permanent has when it gains prowess, flanking or ward. It is
/// the ability a printed card has, so each instance triggers separately
/// (rules 702.21, 702.108b and 702.25b). A ward cost that does not lower gives
/// no ability, and [`super::granted_ward`] names the reason where it is asked.
fn part(keyword: &ir::Keyword) -> Option<NodePart> {
    let keyword = intrinsic(keyword);
    if matches!(keyword, ir::Keyword::Prowess) {
        Some(super::prowess())
    } else if matches!(keyword, ir::Keyword::Flanking) {
        Some(super::flanking())
    } else if let ir::Keyword::Ward(cost) = keyword {
        super::ward_cost(&mut Lowering::default(), cost)
            .ok()
            .map(super::ward)
    } else if let ir::Keyword::Landwalk(land) = keyword
        && super::landwalk(land).is_none()
    {
        // Landwalk with no marker is the rule that the printed keyword has
        // (rule 702.14).
        restriction_part(keyword)
    } else {
        None
    }
}

/// The one ability of a keyword that a face prints as one rule.
fn restriction_part(keyword: &ir::Keyword) -> Option<NodePart> {
    let Ok(super::NodeAbility::Group(mut group)) =
        super::declared(&mut Lowering::default(), keyword)
    else {
        return None;
    };
    if group.parts.len() == 1 {
        group.parts.pop()
    } else {
        None
    }
}

/// The companion that a grant of prowess, flanking, ward or a landwalk with
/// no marker binds. The permanent that has it is its source, and that
/// permanent's controller controls the trigger (rule 603.3a).
pub(in crate::oracle_node) fn companion(keyword: &ir::Keyword) -> Option<GrantedAbility> {
    part(keyword).map(|part| GrantedAbility {
        ability: part.ability,
        display: None,
        keyword: true,
        joined: false,
    })
}

/// Whether a permanent that gains the keyword also gains its marker. A
/// creature with flanking is one that flanking does not observe.
pub(in crate::oracle_node) fn has_marker(keyword: &ir::Keyword) -> bool {
    matches!(intrinsic(keyword), ir::Keyword::Flanking)
}

/// Whether `granted` is the flanking ability, which carries its marker.
pub(in crate::oracle_node) fn is_flanking(granted: &GrantedAbility) -> bool {
    granted.keyword && granted.ability == super::flanking().ability
}

/// The quality of a protection keyword that names only fixed colors.
pub(in crate::oracle_node) fn color_protection(keyword: &ir::Keyword) -> Option<&ir::Protection> {
    let ir::Keyword::Protection(quality) = intrinsic(keyword) else {
        return None;
    };
    colors(quality).map(|_| quality.as_ref())
}

/// The color set of a protection keyword that names only fixed colors, as
/// the captured-color protection contribution reads it.
pub(in crate::oracle_node) fn color_mask(keyword: &ir::Keyword) -> Option<i64> {
    let colors = colors(color_protection(keyword)?)?;
    Some(
        colors
            .into_iter()
            .fold(0, |mask, color| mask | i64::from(color.runtime_bit())),
    )
}

/// The fixed colors of a quality, or `None` when any part of it is another
/// quality.
fn colors(quality: &ir::Protection) -> Option<Vec<ManaColor>> {
    match quality {
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::Color(color),
        } => vocabulary::fixed_color(color)
            .filter(|color| *color != ManaColor::Colorless)
            .map(|color| vec![color]),
        ir::Protection::Each(qualities) => {
            if qualities.is_empty() {
                return None;
            }
            qualities
                .iter()
                .map(colors)
                .collect::<Option<Vec<_>>>()
                .map(|parts| parts.concat())
        }
        ir::Protection::Objects { .. }
        | ir::Protection::Players(..)
        | ir::Protection::EachNotedCreatureType
        | ir::Protection::EachWinningColor => None,
    }
}

/// Whether a marker stands for the whole keyword. Flanking has a marker
/// that a filter tests, but a grant of the marker alone has no trigger.
pub(super) fn marker_is_whole(marker: GrantedKeyword) -> bool {
    marker != GrantedKeyword::Flanking
}
