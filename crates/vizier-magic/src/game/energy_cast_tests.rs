//! Energy payment is priced from the announced spell face, including alternate faces.
use crate::game::MagicCommand;
use crate::game::test_support::Driver;
use crate::state::{GameInt, ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn energy_cast_uses_affordable_spell_face_and_preserves_checkpoints() {
    copied_energy_trigger_requires_its_own_controller_to_have_cast_the_source();
    for layout in ["modal_dfc", "split", "adventure"] {
        let oracle = "When this creature enters, you get {E}{E}. Then if you cast it from your hand, exile cards from the top of your library until you exile a nonland card. You may cast that card by paying an amount of {E} equal to its mana value rather than paying its mana cost.";
        let subject = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000008151", "name":"Generic Energy Face Subject", "layout":"normal",
            "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":oracle,
        });
        let hit = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000008152", "name": if layout == "split" { "Generic Expensive Face // Generic Cheap Face" } else { "Generic Expensive Face" }, "layout":layout,
            "card_faces":[
                {"name":"Generic Expensive Face", "mana_cost":"{3}", "type_line": if layout == "split" { "Sorcery" } else { "Creature" }, "oracle_text": if layout == "split" { "You gain 1 life." } else { "" }, "power":"2", "toughness":"3"},
                {"name":"Generic Cheap Face", "mana_cost":"{1}", "type_line": if layout == "modal_dfc" { "Creature" } else if layout == "adventure" { "Sorcery — Adventure" } else { "Sorcery" }, "oracle_text": if layout == "modal_dfc" { "" } else { "You gain 1 life." }, "power":"2", "toughness":"3"},
            ],
        });
        let pack = CardPack::from_json_lines(&format!("{subject}\n{hit}")).unwrap();
        let subject = pack.id_for_name("Generic Energy Face Subject").unwrap();
        let hit = pack
            .id_for_oracle("00000000-0000-4000-8000-000000008152")
            .unwrap();
        let expected_face = pack.catalog().card(hit).unwrap().faces[1];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([81; 16]),
            [81; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    PuzzleCard {
                        definition: subject,
                        owner: PlayerId(1),
                        zone: ZoneKind::Hand,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                    PuzzleCard {
                        definition: hit,
                        owner: PlayerId(1),
                        zone: ZoneKind::Library,
                        tapped: false,
                        plus_one_counters: 0,
                        attached_to: None,
                    },
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: source },
        );
        for _ in 0..4 {
            driver.pass_holder(&mut engine);
        }
        let choice = engine.pending_object_choice_decision().unwrap_or_else(|| {
            panic!(
                "{layout}: affordable back face, energy {:?}, stack {:?}, cursor {:?}",
                engine.player(PlayerId(1)).unwrap().counters,
                engine.stack_objects(),
                engine.in_flight
            )
        });
        assert_eq!(choice.candidates.len(), 1, "{layout}");
        driver.checkpoint(&engine);
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: choice.candidates[0],
            },
        );
        let spell = engine
            .state
            .active_object(*engine.stack_objects().last().unwrap())
            .unwrap();
        assert_eq!(
            spell.representation.card_like().unwrap().face.face,
            expected_face,
            "{layout}"
        );
        assert!(
            matches!(&spell.role, ObjectRole::Spell(spell) if spell.cast_via == crate::state::CastMethod::Alternative(super::ENERGY_CAST))
        );
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .counters
                .get(&super::super::counter_kind::ENERGY_COUNTER),
            Some(&GameInt::new(1)),
            "{layout}"
        );
        driver.checkpoint(&engine);
    }
}

fn copied_energy_trigger_requires_its_own_controller_to_have_cast_the_source() {
    let subject = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000008153", "name":"Generic Copied Energy Subject", "layout":"normal",
        "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"3",
        "oracle_text":"When this creature enters, you get {E}{E}. Then if you cast it from your hand, exile cards from the top of your library until you exile a nonland card. You may cast that card by paying an amount of {E} equal to its mana value rather than paying its mana cost.",
    });
    let hit = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000008154", "name":"Generic Copied Energy Hit", "layout":"normal",
        "mana_cost":"{0}", "type_line":"Creature", "power":"1", "toughness":"1", "oracle_text":"",
    });
    let pack = CardPack::from_json_lines(&format!("{subject}\n{hit}")).unwrap();
    let subject = pack.id_for_name("Generic Copied Energy Subject").unwrap();
    let hit = pack.id_for_name("Generic Copied Energy Hit").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: subject,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: hit,
                    owner: PlayerId(2),
                    zone: ZoneKind::Library,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let ability = engine.stack_objects()[0];
    let mut draft = engine.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[crate::PositionEdit::CopyStackAbility {
                object: ability,
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let mut copied = draft.fork(1, MatchId([84; 16])).unwrap();
    let mut driver = Driver::new();
    driver.checkpoint(&copied);
    driver.pass_holder(&mut copied);
    driver.pass_holder(&mut copied);
    assert!(copied.pending_object_choice_decision().is_none());
    assert_eq!(
        copied.stack_objects().len(),
        1,
        "only the original trigger remains"
    );
    assert_eq!(
        copied
            .objects_in(copied.location(ZoneKind::Library, Some(PlayerId(2))))
            .len(),
        1
    );
    assert_eq!(
        copied
            .player(PlayerId(2))
            .unwrap()
            .counters
            .get(&super::super::counter_kind::ENERGY_COUNTER),
        Some(&GameInt::new(2))
    );
    for player in [PlayerId(1), PlayerId(2)] {
        copied.semantic_reference_graph(player).unwrap();
    }
}
