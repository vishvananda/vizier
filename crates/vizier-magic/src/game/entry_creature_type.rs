//! Creature-type entry declarations use the pinned subtype vocabulary, linked
//! once at cardpack load. Mode handles are subtype IDs plus one, never names.
use super::super::in_flight::InFlightAction;
use super::{MagicEngine, MagicOutcome, PendingModeDecision};
use crate::state::{ModeId, TypedValue};
use vizier_core::PlayerId;

/// The exact incarnation's linked choice, including a retained public snapshot.
pub(in crate::game) fn recorded(
    query: super::super::query::RulesQuery<'_>,
    source: &crate::state::ObjectReference,
) -> Option<vizier_content_magic::SubtypeId> {
    query
        .reference_object(source)?
        .designations
        .iter()
        .find_map(|designation| {
            if designation.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                && designation.slot == 0
                && let TypedValue::CreatureType(subtype) = designation.value
            {
                Some(subtype)
            } else {
                None
            }
        })
}

pub(super) fn answer(engine: &MagicEngine, modes: &[ModeId]) -> Option<TypedValue> {
    let [mode] = modes else {
        return None;
    };
    let subtype = vizier_content_magic::SubtypeId::from_index(mode.0.checked_sub(1)?);
    engine
        .pack
        .creature_types
        .contains(&subtype)
        .then_some(TypedValue::CreatureType(subtype))
}

pub(super) fn pending(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    authority: PlayerId,
) -> MagicOutcome {
    MagicOutcome::SuspendedModes(PendingModeDecision {
        allow_repetition: false,
        budget: None,
        id: cursor.decision,
        player: cursor.decision_player,
        authority,
        spell: cursor.subject.object(),
        expected_revision: cursor.decision_revision,
        minimum: 1,
        maximum: 1,
        modes: engine
            .pack
            .creature_types
            .iter()
            .map(|id| ModeId(id.index() + 1))
            .collect(),
    })
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::CardPack;
    use vizier_core::MatchId;

    pub(in crate::game) fn creature_choice_accepts_every_pinned_type_and_rejects_other_subtypes() {
        let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000000966","name":"Generic Type Selector","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs this enchantment enters, choose a creature type."}"#).unwrap();
        let card = pack.id_for_name("Generic Type Selector").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([19; 16]),
            [19; 32],
            pack,
            [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
            1,
        )
        .unwrap();
        for name in vizier_content_magic::CREATURE_SUBTYPES.lines() {
            let subtype = engine
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(name)
                .unwrap();
            assert_eq!(
                answer(&engine, &[ModeId(subtype.index() + 1)]),
                Some(TypedValue::CreatureType(subtype)),
                "{name}"
            );
        }
        let aura = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for("Aura")
            .unwrap();
        assert_eq!(answer(&engine, &[ModeId(aura.index() + 1)]), None);
        assert_eq!(answer(&engine, &[ModeId(0)]), None);
        assert_eq!(answer(&engine, &[ModeId(u32::MAX)]), None);
        assert_eq!(answer(&engine, &[]), None);
        assert_eq!(answer(&engine, &[ModeId(1), ModeId(2)]), None);
    }
}
