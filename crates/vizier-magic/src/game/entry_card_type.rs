//! Card-type entry choices use the pinned card-type registry, not a text list.
use super::super::in_flight::InFlightAction;
use super::{MagicEngine, MagicOutcome, PendingModeDecision};
use crate::state::{ModeId, TypedValue};
use vizier_content_magic::CardTypeId;
use vizier_core::PlayerId;

pub(in crate::game) fn options(engine: &MagicEngine) -> Vec<(ModeId, String)> {
    engine
        .pack
        .catalog()
        .registries
        .card_types
        .entries()
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let id = u32::try_from(index).ok()?.checked_add(1)?;
            Some((ModeId(id), entry.external_id.clone()))
        })
        .collect()
}

pub(super) fn answer(engine: &MagicEngine, modes: &[ModeId]) -> Option<TypedValue> {
    let [mode] = modes else {
        return None;
    };
    let card_type = CardTypeId::from_index(mode.0.checked_sub(1)?);
    engine
        .pack
        .catalog()
        .registries
        .card_types
        .get(card_type)
        .map(|_| TypedValue::CardType(card_type))
}

pub(super) fn pending(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    authority: PlayerId,
) -> MagicOutcome {
    let modes = options(engine).into_iter().map(|(mode, _)| mode).collect();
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
        modes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_type_choice_accepts_registered_types_and_rejects_invalid_modes() {
        let pack = crate::game::test_support::supported_playtest_pack();
        let card = pack.id_for_name("Urza's Bauble").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            vizier_core::MatchId([71; 16]),
            [71; 32],
            pack,
            [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
            1,
        )
        .unwrap();
        for (index, entry) in engine
            .pack
            .catalog()
            .registries
            .card_types
            .entries()
            .iter()
            .enumerate()
        {
            let index = u32::try_from(index).unwrap();
            let card_type = CardTypeId::from_index(index);
            assert_eq!(
                answer(&engine, &[ModeId(index + 1)]),
                Some(TypedValue::CardType(card_type)),
                "{}",
                entry.external_id
            );
        }
        let options = options(&engine);
        let registry = &engine.pack.catalog().registries.card_types;
        assert_eq!(options.len(), registry.entries().len());
        for (index, (mode, label)) in options.iter().enumerate() {
            assert_eq!(mode.0, u32::try_from(index).unwrap() + 1);
            assert_eq!(label, &registry.entries()[index].external_id);
        }
        assert_eq!(answer(&engine, &[ModeId(0)]), None);
        assert_eq!(answer(&engine, &[ModeId(u32::MAX)]), None);
        assert_eq!(answer(&engine, &[]), None);
        assert_eq!(answer(&engine, &[ModeId(1), ModeId(2)]), None);
    }
}
