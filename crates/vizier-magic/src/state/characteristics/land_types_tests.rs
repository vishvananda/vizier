use super::apply_selected_card_types;
use crate::{CardPack, MagicEngine};
use vizier_content_magic::{BasicLandType, CardTypeChangeMode, PermanentType};
use vizier_core::{MatchId, PlayerId};

pub(super) fn basic_land_replacement_obeys_ability_layers() {
    let target_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000a21","name":"Generic Land Replacement Target","layout":"normal","type_line":"Artifact Creature — Rogue","colors":["U"],"power":"2","toughness":"2","oracle_text":"{T}: Add {U}."}"#;
    let mut sources = vec![target_source.to_owned()];
    for (index, land) in BasicLandType::ALL.into_iter().enumerate() {
        sources.push(
            serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 3000 + index),
                "name": land.oracle_name(),
                "layout": "normal",
                "type_line": format!("Basic Land — {}", land.oracle_name()),
            })
            .to_string(),
        );
    }
    let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
    let target_card = pack.id_for_name("Generic Land Replacement Target").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([41; 16]),
        [42; 32],
        pack,
        [
            (PlayerId(1), vec![target_card, target_card]),
            (PlayerId(2), vec![target_card, target_card]),
        ],
        2,
    )
    .unwrap();
    let target = engine
        .state
        .objects()
        .iter()
        .map(|(id, _)| id)
        .next()
        .unwrap();
    let catalog = engine.pack.catalog();
    let baseline = engine.current_characteristics(target).unwrap();
    assert_eq!(baseline.abilities.len(), 1);
    for land in BasicLandType::ALL {
        let mut current = baseline.clone();
        apply_selected_card_types(
            catalog,
            &engine.characteristic_rules,
            &mut current,
            [Some(PermanentType::Land), None, None, None],
            Some(land.oracle_name()),
            CardTypeChangeMode::Replace,
        )
        .unwrap();
        let (subtype, mana) = engine.characteristic_rules.basic_land_types[&land];
        assert_eq!(current.abilities, [mana]);
        assert!(!current.abilities.contains(&baseline.abilities[0]));
        assert_eq!(current.type_line.subtypes, [subtype]);
        assert_eq!(current.colors, baseline.colors);

        let mut added = baseline.clone();
        apply_selected_card_types(
            catalog,
            &engine.characteristic_rules,
            &mut added,
            [Some(PermanentType::Land), None, None, None],
            Some(land.oracle_name()),
            CardTypeChangeMode::RetainExisting,
        )
        .unwrap();
        assert!(added.abilities.contains(&baseline.abilities[0]));
    }
}
