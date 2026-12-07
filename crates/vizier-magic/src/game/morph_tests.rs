use super::{ability, is_morph_action};
use crate::CardPack;
use crate::game::{AbilityActivation, MagicEngine, PlayerId};
use crate::state::ZoneKind;
use vizier_core::MatchId;

pub(crate) fn assert_only_the_printed_morph_ability_is_a_morph_action() {
    let sources = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a137","name":"Generic Morph Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Morph {U}","power":"3","toughness":"1","keywords":["Morph"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a138","name":"Generic Ordinary Subject","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"","power":"3","toughness":"1","keywords":[]}"#,
    ];
    let pack = CardPack::from_json_lines(&sources.join("\n")).expect("generic cards");
    let morph = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000a137")
        .expect("morph");
    let ordinary = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000a138")
        .expect("ordinary");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"morph-recognizer"),
        [23; 32],
        pack,
        [
            (PlayerId(1), vec![morph, ordinary]),
            (PlayerId(2), vec![ordinary, ordinary]),
        ],
        2,
    )
    .expect("engine");
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let morph_object = hand
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(morph))
        .expect("morph in hand");
    let ordinary_object = hand
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(ordinary))
        .expect("ordinary in hand");
    let ordinal = ability(&engine, morph_object)
        .expect("printed morph")
        .ordinal;
    assert!(is_morph_action(
        &engine,
        AbilityActivation {
            source: morph_object,
            ability_ordinal: ordinal
        }
    ));
    assert!(!is_morph_action(
        &engine,
        AbilityActivation {
            source: morph_object,
            ability_ordinal: ordinal + 1
        }
    ));
    assert!(!is_morph_action(
        &engine,
        AbilityActivation {
            source: ordinary_object,
            ability_ordinal: ordinal
        }
    ));
}
