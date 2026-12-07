use super::*;
use crate::{VisibleStackObject, VisibleStackObjectKind};

fn recipe_text(engine: &MagicEngine, recipe: &crate::VisibleTextRecipe) -> String {
    let (blocks, complete) = recipe.render_with(
        engine.card_pack().catalog(),
        engine.card_pack().canonical_hash(),
        &mut vizier_content_magic::RulesTextCache::default(),
    );
    assert!(complete);
    blocks
        .iter()
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect()
}

const BEAR: &str = "00000000-0000-4000-8000-00000000a001";
const JUMP: &str = "00000000-0000-4000-8000-00000000a002";
const RULES_TEXT_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a001","name":"Projection Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a002","name":"Projection Jump","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target creature gains flying until end of turn."}"#,
);

#[test]
fn current_rules_text_adds_and_removes_a_temporary_keyword() {
    let pack = CardPack::from_json_lines(RULES_TEXT_CARDS).expect("rules-text card pack");
    let bear = pack.id_for_oracle(BEAR).expect("bear");
    let jump = pack.id_for_oracle(JUMP).expect("Jump");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"rules-text-jump!"),
        [73; 32],
        pack,
        [
            (p1, vec![bear, bear, bear, jump]),
            (p2, vec![bear, bear, bear, bear]),
        ],
        2,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;
    let mut command = 1;

    let bear_spell = object_in(&engine, Some(p1), ZoneKind::Hand, BEAR);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::CastSpell { object: bear_spell },
    );
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    let jump_spell = object_in(&engine, Some(p1), ZoneKind::Hand, JUMP);
    cast_target(
        &mut engine,
        p1,
        &mut command,
        jump_spell,
        Target::Object(permanent),
    );
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);

    let projection = engine.project(p1);
    let bear_handle = projection
        .battlefield
        .iter()
        .find(|value| value.definition == crate::VisiblePermanentDefinition::Card(bear))
        .expect("visible bear")
        .handle;
    let detail = projection
        .permanent_details
        .iter()
        .find(|value| value.handle == bear_handle)
        .expect("bear detail");
    assert!(detail.rules_text_complete);
    let flying = detail
        .rules_text
        .iter()
        .find(|block| {
            block
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<String>()
                == "Flying"
        })
        .expect("temporary flying text");
    assert_eq!(
        flying.provenance,
        crate::VisibleRulesTextProvenance::Granted
    );
    let mut handles = ViewerProjection::new(p1, 11);
    let live = engine.project_with(&mut handles);
    let recipes = crate::game::player_view::text::recipes(&engine, &handles, &live).unwrap();
    let live_handle = live
        .battlefield
        .iter()
        .find(|value| value.definition == crate::VisiblePermanentDefinition::Card(bear))
        .unwrap()
        .handle;
    let recipe = &recipes[&live_handle];
    let (rendered, complete) = recipe.render_with(
        engine.card_pack().catalog(),
        engine.card_pack().canonical_hash(),
        &mut vizier_content_magic::RulesTextCache::default(),
    );
    assert!(complete);
    assert_eq!(
        rendered, detail.rules_text,
        "client formatting preserves granted provenance"
    );
    assert!(
        recipe
            .keywords
            .iter()
            .any(|item| { item.provenance == crate::VisibleRulesTextProvenance::Granted })
    );
    assert!(recipe_text(&engine, recipe).contains("Flying"));

    advance_to_next_turn(&mut engine, &mut command);
    let projection = engine.project(p1);
    let detail = projection
        .permanent_details
        .iter()
        .find(|value| value.handle == bear_handle)
        .expect("bear detail after cleanup");
    assert!(detail.rules_text_complete);
    assert!(
        detail
            .rules_text
            .iter()
            .flat_map(|block| &block.tokens)
            .all(|token| token.text != "Flying")
    );
}

const RELIC: &str = "00000000-0000-4000-8000-00000000a003";
const WITNESS: &str = "00000000-0000-4000-8000-00000000a004";
const ABILITY_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a003","name":"Projection Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Draw a card.\n{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a004","name":"Projection Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":"Whenever another creature enters, you gain 1 life."}"#,
);

fn ability_engine(oracle: &str) -> (MagicEngine, vizier_content_magic::CardDefId, ObjectId, u64) {
    let pack = CardPack::from_json_lines(ABILITY_CARDS).expect("ability card pack");
    let definition = pack.id_for_oracle(oracle).expect("source definition");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"stack-source-qa!"),
        [74; 32],
        pack,
        [(p1, vec![definition; 5]), (p2, vec![definition; 5])],
        2,
    )
    .expect("engine");
    let mut command = 1;
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;
    let source = object_in(&engine, Some(p1), ZoneKind::Hand, oracle);
    submit(
        &mut engine,
        p1,
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    let spell = engine.project(p1).stack.remove(0);
    assert_eq!(spell.object_kind, Some(VisibleStackObjectKind::Spell));
    assert_eq!(spell.definition, Some(definition));
    assert!(spell.source_definition.is_none());
    pass(&mut engine, p1, &mut command);
    pass(&mut engine, p2, &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, oracle);
    (engine, definition, source, command)
}

fn activate(engine: &mut MagicEngine, source: ObjectId, ordinal: u32, command: &mut u64) {
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
}

fn stack_text(stack: &VisibleStackObject) -> String {
    stack
        .rules_text
        .iter()
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect()
}

#[test]
fn stack_abilities_project_source_identity_and_only_the_selected_rules() {
    let (mut engine, definition, source, mut command) = ability_engine(RELIC);
    activate(&mut engine, source, 0, &mut command);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::new(viewer, 12);
        let view = engine.project_with(&mut projection);
        let ability = &view.stack[0];
        assert_eq!(
            ability.object_kind,
            Some(VisibleStackObjectKind::ActivatedAbility)
        );
        assert_eq!(ability.definition, None, "an ability is not a spell card");
        assert_eq!(ability.source_definition, Some(definition));
        assert_eq!(ability.source, Some(view.battlefield[0].handle));
        assert_ne!(
            ability.source,
            Some(ability.handle),
            "independent stack identity"
        );
        assert!(ability.rules_text_complete);
        assert_eq!(stack_text(ability), "{T}: Draw a card.");
        assert!(ability.rules_text[0].ability.is_some());
        let recipes = crate::game::player_view::text::recipes(&engine, &projection, &view).unwrap();
        let recipe = &recipes[&ability.handle];
        assert_eq!(recipe.abilities.len(), 1);
        assert_eq!(recipe_text(&engine, recipe), stack_text(ability));
    }
}

#[test]
fn player_view_keeps_action_labels_and_renders_object_prose_from_recipes() {
    let (mut engine, _, source, mut command) = ability_engine(RELIC);
    let mut legacy_projection = ViewerProjection::new(PlayerId(1), 17);
    let legacy = engine.project_with(&mut legacy_projection);
    let legacy_activation = legacy
        .actions
        .iter()
        .find(|action| {
            action.kind == crate::VisibleActionKind::ActivateAbility
                && action.ability_ordinal == Some(0)
        })
        .expect("activation offer");
    assert!(!legacy_activation.label.is_empty());
    let mut player_projection = ViewerProjection::for_player_view(PlayerId(1), 17);
    let player = engine.project_with(&mut player_projection);
    let player_activation = player
        .actions
        .iter()
        .find(|action| {
            action.kind == crate::VisibleActionKind::ActivateAbility
                && action.ability_ordinal == Some(0)
        })
        .expect("activation offer");
    assert_eq!(player_activation.label, legacy_activation.label);
    assert_eq!(player_activation.label, "{T}: Draw a card.");
    let mut search_projection = ViewerProjection::for_search(PlayerId(1), 17);
    let search = engine.project_with(&mut search_projection);
    assert!(
        search
            .actions
            .iter()
            .filter(|action| { action.kind == crate::VisibleActionKind::ActivateAbility })
            .all(|action| action.label.is_empty())
    );
    assert!(
        player
            .permanent_details
            .iter()
            .all(|detail| detail.rules_text.is_empty())
    );

    activate(&mut engine, source, 0, &mut command);
    let legacy = engine.project(PlayerId(1));
    let mut player_projection = ViewerProjection::for_player_view(PlayerId(1), 18);
    let player = engine.project_with(&mut player_projection);
    assert_eq!(player.stack.len(), 1);
    assert!(player.stack[0].rules_text.is_empty());
    let recipes = crate::game::player_view::text::recipes(&engine, &player_projection, &player)
        .expect("typed stack recipes");
    assert_eq!(
        recipe_text(&engine, &recipes[&player.stack[0].handle]),
        stack_text(&legacy.stack[0])
    );
}

#[test]
fn sacrificed_sources_keep_identity_and_distinct_ability_text_on_the_stack() {
    let (mut engine, definition, source, mut command) = ability_engine(RELIC);
    activate(&mut engine, source, 0, &mut command);
    activate(&mut engine, source, 1, &mut command);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::new(viewer, 13);
        let view = engine.project_with(&mut projection);
        assert!(view.battlefield.is_empty());
        assert_eq!(view.stack.len(), 2);
        for ability in &view.stack {
            assert_eq!(ability.source_definition, Some(definition));
            assert_eq!(
                ability.source, None,
                "do not expose an expired source handle"
            );
            assert!(ability.rules_text_complete);
        }
        assert_eq!(stack_text(&view.stack[0]), "{T}: Draw a card.");
        assert_eq!(
            stack_text(&view.stack[1]),
            "{1}, Sacrifice this artifact: Flip a coin. If you win the flip, create a 5/5 colorless Djinn artifact creature token with flying. If you lose the flip, this artifact deals 5 damage to you."
        );
        assert_ne!(
            view.stack[0].rules_text[0].ability,
            view.stack[1].rules_text[0].ability
        );
        let recipes = crate::game::player_view::text::recipes(&engine, &projection, &view).unwrap();
        for ability in &view.stack {
            assert_eq!(
                recipe_text(&engine, &recipes[&ability.handle]),
                stack_text(ability)
            );
        }
    }
}

#[test]
fn triggered_abilities_project_the_source_and_trigger_description() {
    let (mut engine, definition, _, mut command) = ability_engine(WITNESS);
    let creature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WITNESS);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: creature },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let view = engine.project(PlayerId(2));
    let trigger = &view.stack[0];
    assert_eq!(
        trigger.object_kind,
        Some(VisibleStackObjectKind::TriggeredAbility)
    );
    assert_eq!(trigger.source_definition, Some(definition));
    assert_eq!(trigger.source, Some(view.battlefield[0].handle));
    assert!(trigger.rules_text_complete);
    assert_eq!(
        stack_text(trigger),
        "Whenever another creature enters, you gain 1 life."
    );
}

#[test]
fn stack_presentation_does_not_reveal_face_down_or_private_last_known_sources() {
    let (mut engine, _, source, mut command) = ability_engine(RELIC);
    activate(&mut engine, source, 1, &mut command);
    let object = engine.stack_objects()[0];
    let crate::state::ObjectRole::StackAbility(ability) =
        &engine.state.objects().get(object).expect("ability").role
    else {
        panic!("stack ability");
    };
    let crate::state::ObjectReference::LastKnown(id) = ability.source else {
        panic!("last-known source");
    };
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = crate::state::VisibilityScope::Private;
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::new(viewer, 14);
        let view = engine.project_with(&mut projection);
        assert!(view.stack[0].source_definition.is_none());
        assert!(view.stack[0].rules_text.is_empty());
        let recipes = crate::game::player_view::text::recipes(&engine, &projection, &view).unwrap();
        assert!(!recipes.contains_key(&view.stack[0].handle));
    }
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = crate::state::VisibilityScope::Public;
        let crate::state::Representation::CardLike(card) = &mut snapshot.object.representation
        else {
            panic!("card");
        };
        card.face.face_down = Some(crate::state::RuleTag(1));
    });
    let view = engine.project(PlayerId(2));
    assert!(view.stack[0].source_definition.is_none());
    assert!(view.stack[0].rules_text.is_empty());
}
