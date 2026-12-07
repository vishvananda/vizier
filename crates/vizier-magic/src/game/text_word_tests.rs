use super::*;
use crate::state::{Color, TextWordSubstitution};
use vizier_content_magic::{
    BasicLandType, ManaColor, ReminderPolicy, RulesTextRenderer, StaticRestriction, TextWordDomain,
};

const LAND_SHIFT: &str = "00000000-0000-4000-8000-000000000171";
const COLOR_SHIFT: &str = "00000000-0000-4000-8000-000000000172";
const WORDLING: &str = "00000000-0000-4000-8000-000000000173";
const KNIGHT: &str = "00000000-0000-4000-8000-000000000174";
const COLOR_SETTER: &str = "00000000-0000-4000-8000-000000000175";

const TEXT_WORD_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000171","name":"Land Shift","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one basic land type with another."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Color Shift","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Wordling","layout":"normal","mana_cost":"{0}","type_line":"Creature — Island","oracle_text":"Islandwalk","power":"2","toughness":"2","keywords":["Islandwalk"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Test Knight","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human Knight","oracle_text":"Protection from red","power":"2","toughness":"2","colors":["W"],"keywords":["Protection"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Blue Setter","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue."}"#,
);

pub(in crate::game) fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(TEXT_WORD_CARDS).expect("text-word card pack");
    let land_shift = pack.id_for_oracle(LAND_SHIFT).expect("land shift");
    let color_shift = pack.id_for_oracle(COLOR_SHIFT).expect("color shift");
    let wordling = pack.id_for_oracle(WORDLING).expect("wordling");
    let knight = pack.id_for_oracle(KNIGHT).expect("knight");
    let color_setter = pack.id_for_oracle(COLOR_SETTER).expect("color setter");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"text-word-test!!"),
        [37; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![land_shift, color_shift, wordling, knight, color_setter],
            ),
            (PlayerId(2), vec![wordling; 5]),
        ],
        5,
    )
    .expect("engine")
}

fn assert_client_text_recipe_matches_projection(engine: &MagicEngine, object: ObjectId) {
    let mut projection = ViewerProjection::new(PlayerId(1), 17);
    let view = engine.project_with(&mut projection);
    let handle = projection.handle(object);
    let recipes = crate::game::player_view::text::recipes(engine, &projection, &view).unwrap();
    let recipe = &recipes[&handle];
    let renderer = RulesTextRenderer::new(engine.card_pack().catalog(), ReminderPolicy::None);
    let rendered_text = renderer.render_current(
        recipe.effective_name,
        &recipe
            .abilities
            .iter()
            .map(|item| item.ability)
            .collect::<Vec<_>>(),
        &recipe
            .keywords
            .iter()
            .map(|item| item.keyword)
            .collect::<Vec<_>>(),
        &recipe.substitutions,
    );
    let expected = view
        .permanent_details
        .iter()
        .find(|detail| detail.handle == handle)
        .expect("permanent detail");
    assert!(expected.rules_text_complete);
    assert!(rendered_text.is_complete());
    let blocks = rendered_text
        .blocks
        .iter()
        .map(|block| {
            block
                .tokens
                .iter()
                .map(|token| token.plain_text(engine.card_pack().catalog()).unwrap())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    let projected = expected
        .rules_text
        .iter()
        .map(|block| {
            block
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert_eq!(blocks, projected);
}

/// Resolves the knight, targets it with the color setter, then suspends a color
/// shift aimed at that spell.
pub(in crate::game) fn suspend_color_setter_shift(
    engine: &mut MagicEngine,
    command: &mut u64,
) -> (ObjectId, super::super::PendingTextWordDecision) {
    let knight = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, KNIGHT);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: knight },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    let knight = object_in(engine, None, ZoneKind::Battlefield, KNIGHT);

    let color_setter = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, COLOR_SETTER);
    cast_target(
        engine,
        PlayerId(1),
        command,
        color_setter,
        Target::Object(knight),
    );
    let color_setter = *engine.stack_objects().last().expect("color setter spell");
    (
        knight,
        suspend_text_shift(engine, command, COLOR_SHIFT, color_setter),
    )
}

#[test]
fn pending_text_word_choice_restores_from_its_serialization_record() {
    let mut engine = engine();
    let mut command = 1;
    let (_, decision) = suspend_color_setter_shift(&mut engine, &mut command);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("pending text-word restore");
    assert_eq!(restored.state, engine.state);

    let answer = decision
        .choose(TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Red,
        })
        .expect("distinct colors");
    let metadata = meta(&engine, PlayerId(1), command);
    let expected = engine.submit(metadata, answer.clone());
    committed(&expected);
    assert_eq!(restored.submit(metadata, answer), expected);
    assert_eq!(restored.state, engine.state);
    assert_eq!(restored.batches(), engine.batches());
}

#[test]
fn color_words_rewrite_captured_continuous_effect_values() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let (knight, decision) = suspend_color_setter_shift(&mut engine, &mut command);
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose(TextWordSubstitution::Color {
                    from: Color::Blue,
                    to: Color::Red,
                })
                .expect("distinct colors"),
        ),
    );
    command += 1;

    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(
        engine
            .current_characteristics(knight)
            .expect("recolored knight")
            .colors
            .bits(),
        ManaColor::Red.runtime_bit()
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

fn suspend_text_shift(
    engine: &mut MagicEngine,
    command: &mut u64,
    oracle: &str,
    target: ObjectId,
) -> super::super::PendingTextWordDecision {
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    cast_target(engine, PlayerId(1), command, spell, Target::Object(target));
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedTextWord(decision) = outcome else {
        panic!("text-word decision: {outcome:?}");
    };
    decision
}

#[test]
fn basic_land_words_follow_a_spell_into_its_permanent_successor() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let creature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WORDLING);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: creature },
    );
    let creature_spell = *engine.stack_objects().last().expect("creature spell");
    let decision = suspend_text_shift(&mut engine, &mut command, LAND_SHIFT, creature_spell);

    assert_eq!(decision.domain, TextWordDomain::BasicLandType);
    assert_eq!(decision.target, creature_spell);
    assert!(engine.project(PlayerId(1)).text_word.is_some());
    assert!(engine.project(PlayerId(2)).text_word.is_none());
    assert!(
        decision
            .choose(TextWordSubstitution::BasicLandType {
                from: BasicLandType::Island,
                to: BasicLandType::Island,
            })
            .is_none()
    );
    assert!(
        decision
            .choose(TextWordSubstitution::Color {
                from: Color::Blue,
                to: Color::Green,
            })
            .is_none()
    );

    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose(TextWordSubstitution::BasicLandType {
                    from: BasicLandType::Island,
                    to: BasicLandType::Forest,
                })
                .expect("distinct land words"),
        ),
    );
    command += 1;

    let forest = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Forest")
        .expect("Forest subtype");
    let forestwalk = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Forestwalk")
        .expect("Forestwalk keyword");
    let shifted_spell = engine
        .current_characteristics(creature_spell)
        .expect("shifted spell characteristics");
    assert!(shifted_spell.type_line.subtypes.contains(&forest));
    assert!(shifted_spell.keywords.contains(&forestwalk));
    let stack_text = engine
        .project(PlayerId(1))
        .stack
        .iter()
        .flat_map(|object| &object.rules_text)
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect::<String>();
    assert!(stack_text.contains("Forestwalk"), "{stack_text}");
    assert!(!stack_text.contains("Islandwalk"), "{stack_text}");

    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, WORDLING);
    let shifted_permanent = engine
        .current_characteristics(permanent)
        .expect("shifted permanent characteristics");
    assert!(shifted_permanent.type_line.subtypes.contains(&forest));
    assert!(shifted_permanent.keywords.contains(&forestwalk));
    assert_eq!(
        shifted_permanent.text_substitutions,
        [TextWordSubstitution::BasicLandType {
            from: BasicLandType::Island,
            to: BasicLandType::Forest,
        }]
    );
    let projected = engine.project(PlayerId(1));
    let projected_text = projected
        .permanent_details
        .iter()
        .flat_map(|detail| &detail.rules_text)
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect::<String>();
    assert!(projected_text.contains("Forestwalk"), "{projected_text}");
    assert!(!projected_text.contains("Islandwalk"), "{projected_text}");
    assert_client_text_recipe_matches_projection(&engine, permanent);
    assert_eq!(
        crate::game::text_words::static_restriction(
            &engine,
            &crate::state::ObjectReference::Live(permanent),
            StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
                land_type: BasicLandType::Island,
            },
        ),
        StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
            land_type: BasicLandType::Forest,
        }
    );
    assert_eq!(
        crate::game::text_words::basic_land_type(
            &engine,
            &crate::state::ObjectReference::Live(permanent),
            BasicLandType::Island,
        ),
        BasicLandType::Forest
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn color_words_rewrite_intrinsic_protection_semantics() {
    crate::game::protection::tests::protection_qualities_match_source_type_and_color_independently(
    );
    crate::game::protection::tests::source_attachment_exemption_does_not_disable_other_protection_grants();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let knight = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KNIGHT);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: knight },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let knight = object_in(&engine, None, ZoneKind::Battlefield, KNIGHT);
    let decision = suspend_text_shift(&mut engine, &mut command, COLOR_SHIFT, knight);

    assert_eq!(decision.domain, TextWordDomain::Color);
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose(TextWordSubstitution::Color {
                    from: Color::Red,
                    to: Color::Green,
                })
                .expect("distinct colors"),
        ),
    );

    let grants = crate::state::protection_grants(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        knight,
    )
    .expect("protection grants");
    assert_eq!(grants.len(), 1);
    assert_eq!(
        grants[0].quality,
        crate::state::ProtectionQuality::Color(ManaColor::Green)
    );
    let projected_text = engine
        .project(PlayerId(1))
        .permanent_details
        .iter()
        .flat_map(|detail| &detail.rules_text)
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect::<String>();
    assert!(projected_text.contains("green"), "{projected_text}");
    assert!(!projected_text.contains("red"), "{projected_text}");
    assert_client_text_recipe_matches_projection(&engine, knight);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
