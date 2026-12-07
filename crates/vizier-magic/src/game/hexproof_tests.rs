use super::query::TargetingContext;
use super::test_support::{
    CARDS, Driver, engine_with_card_source_and_opening, object_in, setup_battlefield,
};
use super::{MagicCommand, MagicEngine, Target};
use crate::state::{ObjectReference, ZoneKind};
use vizier_content_magic::AbilityKind;
use vizier_core::{MatchId, PlayerId};

const HEXPROOF: &str = "00000000-0000-4000-8000-00000000e621";
const PLAIN: &str = "00000000-0000-4000-8000-00000000e622";

pub(super) fn hexproof_rejects_opposing_targeting_but_allows_its_controller() {
    super::player_hexproof_tests::player_hexproof_uses_spell_and_ability_controller_and_only_protects_player();
    super::hexproof_from_tests::qualified_hexproof_filters_source_colors_and_ability_controller();
    hexproof_does_not_restrict_targeting_of_a_spell_on_the_stack();
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e621","name":"Generic Hexproof Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"Hexproof","power":"2","toughness":"2","keywords":["Hexproof"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e622","name":"Generic Plain Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"","power":"2","toughness":"2"}"#,
    );
    let (engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"hexproof-target!"),
        &cards,
        &[HEXPROOF, PLAIN],
        &[PLAIN],
    );
    let query = engine.rules_query();
    let spell = TargetingContext {
        ability_kind: Some(AbilityKind::Spell),
        ..TargetingContext::default()
    };
    assert!(!query.allows_targeting(first[0], &ObjectReference::Live(second[0]), spell));
    assert!(!query.allows_targeting(
        first[0],
        &ObjectReference::Live(first[1]),
        TargetingContext {
            source_controller: Some(PlayerId(2)),
            ..spell
        },
    ));
    assert!(query.allows_targeting(first[0], &ObjectReference::Live(first[1]), spell));
    assert!(query.allows_targeting(first[1], &ObjectReference::Live(second[0]), spell));
}

const HEXPROOF_CREATURE: &str = "00000000-0000-4000-8000-00000000f101";
const OPPONENT_SPELL: &str = "00000000-0000-4000-8000-00000000f102";

fn engine_with_hexproof_creature_on_stack() -> (
    MagicEngine,
    Driver,
    vizier_core::ObjectId,
    vizier_core::ObjectId,
) {
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f101","name":"Generic Hexproof Creature Spell","layout":"normal","mana_cost":"{0}","type_line":"Creature — Scout","oracle_text":"This spell can't be countered.\nHexproof","power":"2","toughness":"2","keywords":["Hexproof"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f102","name":"Generic Opponent Counterspell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Counter target spell.","colors":["U"]}"#,
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"hexproof-stack!!"),
        cards,
        &[HEXPROOF_CREATURE],
        &[OPPONENT_SPELL],
        1,
    );
    let mut driver = Driver::new();
    let player_a = PlayerId(1);
    let player_b = PlayerId(2);
    let target_card = object_in(&engine, Some(player_a), ZoneKind::Hand, HEXPROOF_CREATURE);
    let source_card = object_in(&engine, Some(player_b), ZoneKind::Hand, OPPONENT_SPELL);
    driver.commit(
        &mut engine,
        player_a,
        MagicCommand::CastSpell {
            object: target_card,
        },
    );
    let stack_spell = {
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
        assert_eq!(stack.len(), 1);
        stack[0]
    };
    (engine, driver, stack_spell, source_card)
}

fn hexproof_does_not_restrict_targeting_of_a_spell_on_the_stack() {
    let (mut engine, mut driver, spell, opponent_source) = engine_with_hexproof_creature_on_stack();
    let query = engine.rules_query();
    assert!(query.allows_targeting(
        spell,
        &ObjectReference::Live(opponent_source),
        TargetingContext {
            source_controller: Some(PlayerId(2)),
            ability_kind: Some(AbilityKind::Spell),
            ..TargetingContext::default()
        },
    ));
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    driver.cast_target(
        &mut engine,
        PlayerId(2),
        opponent_source,
        Target::Object(spell),
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Stack, None)),
        [spell]
    );
}
