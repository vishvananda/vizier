//! A resolving spell reads color words from its current stack text.
use super::test_support::{Driver, assert_recipient_roots, object_in, oracle_fixture_pack};
use crate::state::{Color, TextWordSubstitution, ZoneKind};
use crate::{MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use vizier_content_magic::ManaColor;
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000cb41";
const SHIFT: &str = "00000000-0000-4000-8000-00000000cb43";
const TARGET: &str = "00000000-0000-4000-8000-00000000cb44";
const LAND: &str = "00000000-0000-4000-8000-00000000cb45";

#[test]
fn changed_color_word_is_read_from_the_spell_at_resolution() {
    let spell = format!(
        r#"{{"oracle_id":"{SPELL}","name":"Blue Spell Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn."}}"#
    );
    let shift = format!(
        r#"{{"oracle_id":"{SHIFT}","name":"Color Shift Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}}"#
    );
    let target = format!(
        r#"{{"oracle_id":"{TARGET}","name":"Target Witness","layout":"normal","mana_cost":"{{G}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#
    );
    let land = format!(
        r#"{{"oracle_id":"{LAND}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
    );
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let rules = vizier_content_magic_compiler::default_ruleset().unwrap();
    let source = serde_json::from_str(&spell).unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        vizier_content_magic_compiler::oracle_node::CompilePath::Node,
        "{card:?}"
    );
    let pack = oracle_fixture_pack(&[spell, shift, target, land].join("\n"));
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, A, ZoneKind::Hand),
        place(SHIFT, A, ZoneKind::Hand),
        place(TARGET, B, ZoneKind::Battlefield),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([122; 16]),
        [122; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, A, spell, Target::Object(target));
    let stack_spell = *engine.stack_objects().last().unwrap();
    let shift = object_in(&engine, Some(A), ZoneKind::Hand, SHIFT);
    driver.cast_target(&mut engine, A, shift, Target::Object(stack_spell));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedTextWord(decision) = driver.pass_holder(&mut engine) else {
        panic!("text-word choice")
    };
    assert!(engine.project(A).text_word.is_some());
    assert!(engine.project(B).text_word.is_none());
    driver.commit(
        &mut engine,
        A,
        decision
            .choose(TextWordSubstitution::Color {
                from: Color::Blue,
                to: Color::Red,
            })
            .unwrap(),
    );
    assert_eq!(
        engine
            .current_characteristics(stack_spell)
            .unwrap()
            .text_substitutions,
        [TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Red
        }]
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(target)
            .unwrap()
            .colors
            .bits(),
        ManaColor::Red.runtime_bit()
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn activated_color_word_stays_fixed_across_later_text_changes() {
    let spell = format!(
        r#"{{"oracle_id":"{SPELL}","name":"Blue Ability Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: Target creature becomes blue until end of turn."}}"#
    );
    let shift = format!(
        r#"{{"oracle_id":"{SHIFT}","name":"Color Shift Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}}"#
    );
    let target = format!(
        r#"{{"oracle_id":"{TARGET}","name":"Target Witness","layout":"normal","mana_cost":"{{G}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#
    );
    let land = format!(
        r#"{{"oracle_id":"{LAND}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
    );
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let rules = vizier_content_magic_compiler::default_ruleset().unwrap();
    let source = serde_json::from_str(&spell).unwrap();
    let (path, card) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        vizier_content_magic_compiler::oracle_node::CompilePath::Node,
        "{card:?}"
    );
    let pack = oracle_fixture_pack(&[spell, shift, target, land].join("\n"));
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, A, ZoneKind::Battlefield),
        place(SHIFT, A, ZoneKind::Hand),
        place(TARGET, B, ZoneKind::Battlefield),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([122; 16]),
        [122; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SPELL);
    let activate = |engine: &mut MagicEngine, driver: &mut Driver| {
        let outcome = driver.submit(
            engine,
            A,
            crate::MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target selection {outcome:?}")
        };
        driver.commit(
            engine,
            A,
            decision.choose_single(Target::Object(target)).unwrap(),
        );
    };
    activate(&mut engine, &mut driver);
    assert_recipient_roots(&engine);
    let shift = object_in(&engine, Some(A), ZoneKind::Hand, SHIFT);
    driver.cast_target(&mut engine, A, shift, Target::Object(source));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedTextWord(decision) = driver.pass_holder(&mut engine) else {
        panic!("text-word choice")
    };
    assert!(engine.project(A).text_word.is_some());
    assert!(engine.project(B).text_word.is_none());
    driver.commit(
        &mut engine,
        A,
        decision
            .choose(TextWordSubstitution::Color {
                from: Color::Blue,
                to: Color::Red,
            })
            .unwrap(),
    );
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .text_substitutions,
        [TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Red
        }]
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(target)
            .unwrap()
            .colors
            .bits(),
        ManaColor::Blue.runtime_bit()
    );
    activate(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(target)
            .unwrap()
            .colors
            .bits(),
        ManaColor::Red.runtime_bit()
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn triggered_color_word_is_the_one_of_the_time_it_was_put_on_the_stack() {
    let spell = format!(
        r#"{{"oracle_id":"{SPELL}","name":"Blue Trigger Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"Whenever a creature you control enters, this artifact becomes blue until end of turn."}}"#
    );
    let shift = format!(
        r#"{{"oracle_id":"{SHIFT}","name":"Color Shift Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}}"#
    );
    let entrant = format!(
        r#"{{"oracle_id":"{TARGET}","name":"Entrant Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#
    );
    let land = format!(
        r#"{{"oracle_id":"{LAND}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
    );
    let pack = oracle_fixture_pack(&[spell, shift, entrant, land].join("\n"));
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, A, ZoneKind::Battlefield),
        place(SHIFT, A, ZoneKind::Hand),
        place(TARGET, A, ZoneKind::Hand),
        place(TARGET, A, ZoneKind::Hand),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([123; 16]),
        [123; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SPELL);
    // Cast a creature and let it enter, so that the trigger is on the stack.
    let enter = |engine: &mut MagicEngine, driver: &mut Driver| {
        let object = object_in(engine, Some(A), ZoneKind::Hand, TARGET);
        driver.commit(engine, A, crate::MagicCommand::CastSpell { object });
        for _ in 0..2 {
            assert!(matches!(
                driver.pass_holder(engine),
                MagicOutcome::Committed(_)
            ));
        }
        assert_eq!(engine.stack_objects().len(), 1);
    };
    let colors = |engine: &MagicEngine| {
        engine
            .current_characteristics(source)
            .unwrap()
            .colors
            .bits()
    };
    enter(&mut engine, &mut driver);
    let shift = object_in(&engine, Some(A), ZoneKind::Hand, SHIFT);
    driver.cast_target(&mut engine, A, shift, Target::Object(source));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedTextWord(decision) = driver.pass_holder(&mut engine) else {
        panic!("text-word choice")
    };
    driver.commit(
        &mut engine,
        A,
        decision
            .choose(TextWordSubstitution::Color {
                from: Color::Blue,
                to: Color::Red,
            })
            .unwrap(),
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(colors(&engine), ManaColor::Blue.runtime_bit());
    // A trigger after the change stores the new word.
    enter(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(colors(&engine), ManaColor::Red.runtime_bit());
}
