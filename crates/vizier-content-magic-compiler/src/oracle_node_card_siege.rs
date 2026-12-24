//! The intrinsic ability of a Siege, which no printed text states.

use super::{FaceRefusal, Layout, NodeLine, NormalizedCard, SourceDisplay, oracle_node};

/// A Siege has its defeat as an intrinsic ability, which only reminder text
/// states (rule 310.12b). It has no printed text of its own.
pub(super) fn append_siege_defeat(
    card: &NormalizedCard,
    index: usize,
    abilities: &mut Vec<NodeLine>,
) -> Result<(), FaceRefusal> {
    if !siege_front(card, index) {
        return Ok(());
    }
    let ability = oracle_node::siege::defeat(abilities.len()).map_err(|_| FaceRefusal::Ability)?;
    let line = abilities.last().map_or(0, |last| last.line + 1);
    abilities.push(NodeLine {
        ability,
        line,
        source: String::new(),
        display: SourceDisplay { tokens: Vec::new() },
        companion_of: None,
        following_lines: Vec::new(),
    });
    Ok(())
}

/// Whether this face is the front of a Siege, which casts its other face.
pub(in crate::compiler) fn siege_front(card: &NormalizedCard, index: usize) -> bool {
    index == 0
        && card.layout == Layout::Transform
        && card.faces.len() == 2
        && card.faces.first().is_some_and(|face| {
            face.type_line
                .card_types
                .iter()
                .any(|kind| kind == "Battle")
                && face.type_line.subtypes.iter().any(|kind| kind == "Siege")
        })
}
