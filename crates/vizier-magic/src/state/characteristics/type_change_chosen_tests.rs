use super::{CardTypeChangeMode, apply_card_type_change};
use crate::{CardPack, MagicEngine};
use vizier_core::{MatchId, PlayerId};

pub(super) fn chosen_type_replacement_keeps_noncreature_subtypes_and_other_characteristics() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-00000000c511","name":"Generic Food Shifter","layout":"normal","type_line":"Legendary Artifact Creature — Food Illusion Wizard","oracle_text":"{1}: This creature becomes the creature type of your choice until end of turn.","power":"2","toughness":"3"}"#).unwrap();
    let card = pack.id_for_name("Generic Food Shifter").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([51; 16]),
        [52; 32],
        pack,
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        2,
    )
    .unwrap();
    let object = engine.state.objects().iter().next().unwrap().0;
    let catalog = engine.pack.catalog();
    let original = engine.current_characteristics(object).unwrap();
    let food = catalog.registries.subtypes.id_for("Food").unwrap();
    let mut current = original.clone();
    for name in vizier_content_magic::CREATURE_SUBTYPES.lines() {
        let chosen = catalog.registries.subtypes.id_for(name).unwrap();
        apply_card_type_change(
            catalog,
            &mut current,
            0,
            CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            Some(chosen),
        )
        .unwrap();
        let mut expected = original.clone();
        expected.type_line.subtypes = [food, chosen].into();
        expected.type_line.subtypes.sort_unstable();
        assert_eq!(current, expected, "{name}");
    }
}
