//! Render an Adventure after its main face, or annotate the spell face alone.

use super::{ReminderPolicy, RulesTextRenderReport, RulesTextRenderer, RulesTextToken};
use crate::{CardDefId, CardDefinition, FaceDefId, Layout};

pub(super) fn append(
    renderer: &RulesTextRenderer<'_>,
    card_id: CardDefId,
    card: &CardDefinition,
    rendered_face: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    if card.layout != Layout::Adventure {
        return;
    }
    let Some(adventure) = card.faces.get(1).copied() else {
        return;
    };
    let Some(face) = renderer.ability_source(crate::AbilityOwner::Face(adventure)) else {
        return;
    };
    let before = report.blocks.len();
    if rendered_face == card.default_face {
        renderer.render_face_abilities(card_id, face, report);
    }
    if renderer.reminder_policy == ReminderPolicy::Standard
        && (report.blocks.len() > before || rendered_face == adventure)
        && let Some(last) = report.blocks.last_mut()
    {
        let kind = renderer
            .catalog
            .face(card.default_face)
            .and_then(|face| {
                [
                    "Creature",
                    "Enchantment",
                    "Artifact",
                    "Planeswalker",
                    "Battle",
                ]
                .iter()
                .find(|name| {
                    renderer
                        .catalog
                        .registries
                        .card_types
                        .id_for(name)
                        .is_some_and(|id| face.type_line.card_types.contains(&id))
                })
                .copied()
            })
            .unwrap_or("card")
            .to_ascii_lowercase();
        last.tokens.push(RulesTextToken::Text(format!(
            " (Then exile this card. You may cast the {kind} later from exile.)"
        )));
    }
}
