//! Graveyard discard casting announcements disclose the selected cost cards.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{LastKnownId, ObjectReference, ObjectRole, ObjectState, StackChoices, ZoneKind};

fn paid_cards<'a>(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &'a StackChoices,
) -> Option<&'a [ObjectReference]> {
    let spell = match &object.role {
        ObjectRole::Spell(spell) => spell,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    };
    let face = object.representation.card_like()?.face.face;
    let retrace = spell.cast_via
        == crate::state::CastMethod::Alternative(super::retrace::RETRACE_CAST)
        // A granted ability stays with the card, not with its spell.
        && (engine.pack.rules_graveyard_cards() || super::retrace::has(&engine.pack, face));
    let jump_start = spell.cast_via
        == crate::state::CastMethod::Alternative(super::jump_start::JUMP_START_CAST)
        && (engine.pack.rules_graveyard_cards() || super::jump_start::has(&engine.pack, face));
    let graveyard_discard = spell.cast_via
        == crate::state::CastMethod::Alternative(super::graveyard_discard::GRAVEYARD_DISCARD_CAST)
        && super::graveyard_discard::has(&engine.pack, face);
    if !(retrace || jump_start || graveyard_discard)
        || spell.cast_from != engine.location(ZoneKind::Graveyard, Some(spell.controller))
        || spell.choices != *choices
    {
        return None;
    }
    let groups = spell.cost.additional_object_cost_group_count(
        vizier_content_magic::ActivationSourceDisposition::None,
    )?;
    let count = if graveyard_discard {
        super::graveyard_discard::count(&engine.pack, face)?
    } else {
        1
    };
    if groups < count
        || groups != choices.ordered_objects.len()
        || choices
            .ordered_objects
            .iter()
            .enumerate()
            .any(|(index, reference)| choices.ordered_objects[..index].contains(reference))
    {
        return None;
    }
    // Only the slots of the elected discard cost disclose hand information.
    // Any further cost selections must already be public.
    let paid = choices.ordered_objects.get(..count)?;
    let mut first = None;
    for reference in paid {
        let ObjectReference::LastKnown(id) = reference else {
            return None;
        };
        let snapshot = engine.printed_hand_snapshot(*id)?;
        if snapshot.effective_owner != spell.controller || first == Some(snapshot.object.id) {
            return None;
        }
        first = Some(snapshot.object.id);
        if retrace {
            let land = engine.pack.catalog().registries.card_types.id_for("Land")?;
            if !snapshot
                .characteristics
                .type_line
                .card_types
                .contains(&land)
            {
                return None;
            }
        }
    }
    Some(paid)
}

pub(in crate::game) fn public_selection(
    engine: &MagicEngine,
    object: &ObjectState,
    choices: &StackChoices,
) -> bool {
    let Some(paid) = paid_cards(engine, object, choices) else {
        return false;
    };
    choices.ordered_objects[paid.len()..]
        .iter()
        .all(|reference| {
            let ObjectReference::LastKnown(id) = reference else {
                return false;
            };
            engine
                .rules_query()
                .last_known(*id)
                .is_some_and(|snapshot| {
                    snapshot.visibility == crate::state::VisibilityScope::Public
                })
        })
}

impl MagicEngine {
    pub(super) fn public_graveyard_cast_discard_snapshot(&self, id: LastKnownId) -> bool {
        let selects = |object: &ObjectState| {
            let spell = match &object.role {
                ObjectRole::Spell(spell) => spell,
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => return false,
            };
            paid_cards(self, object, &spell.choices)
                .is_some_and(|paid| paid.contains(&ObjectReference::LastKnown(id)))
        };
        let query = self.rules_query();
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(selects)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == self.state.active_game_id()
                    && announcement.visibility == crate::state::VisibilityScope::Public
                    && selects(&announcement.object)
            })
    }
}
