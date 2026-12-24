//! Exile activation offers respect ownership, visibility and active zones.
use crate::game::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PuzzleCard, PuzzleSetup, ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000ca70";
const HIDDEN: &str = "00000000-0000-4000-8000-00000000ca73";
const INACTIVE: &str = "00000000-0000-4000-8000-00000000ca74";
const LAND: &str = "00000000-0000-4000-8000-00000000ca71";

#[test]
fn only_owned_visible_and_active_exile_abilities_are_offered() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Exile Witness","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Mutant","power":"2","toughness":"1","oracle_text":"{{0}}: Put this card from exile onto the battlefield tapped. Activate only as a sorcery."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Hidden Witness","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Mutant","power":"2","toughness":"1","oracle_text":"{{0}}: Put this card from exile onto the battlefield tapped. Activate only as a sorcery."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Inactive Witness","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Mutant","power":"1","toughness":"1","oracle_text":"{{0}}: Draw a card."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        SOURCE, HIDDEN, INACTIVE, LAND
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SOURCE, A, ZoneKind::Graveyard),
        place(SOURCE, B, ZoneKind::Graveyard),
        place(HIDDEN, A, ZoneKind::Hand),
        place(INACTIVE, A, ZoneKind::Graveyard),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([109; 16]),
        [109; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for (id, owner) in [(SOURCE, A), (SOURCE, B), (INACTIVE, A)] {
        let card = object_in(&engine, Some(owner), ZoneKind::Graveyard, id);
        move_to_zone(
            &mut engine,
            card,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            driver.next_command,
        );
        driver.next_command += 1;
    }
    let hidden = object_in(&engine, Some(A), ZoneKind::Hand, HIDDEN);
    let request = ZoneChangeRequest::move_to(
        hidden,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    let face_down = batch.transitions[0].successors[0].object.id;
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    crate::game::face_down_cast::push_exiled_face_down_event(
        engine.rules_query(),
        hidden,
        &mut events,
    )
    .unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(driver.next_command),
        actor: ActorId(1),
        player: A,
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(999)), events),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    let exile = engine.location(ZoneKind::Exile, None);
    let own = engine
        .objects_in(exile)
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == engine.card_pack().id_for_oracle(SOURCE)
                && engine.owner(*object) == Some(A)
        })
        .unwrap();
    let foreign = engine
        .objects_in(exile)
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == engine.card_pack().id_for_oracle(SOURCE)
                && engine.owner(*object) == Some(B)
        })
        .unwrap();
    let inactive = object_in(&engine, None, ZoneKind::Exile, INACTIVE);
    let command = |source| MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let mut projection = ViewerProjection::for_player_view(A, 7);
    for denied in [foreign, face_down, inactive] {
        assert!(
            engine
                .player_view_action_for_command(&mut projection, A, &command(denied))
                .is_err(),
            "unexpected offer for {denied:?}"
        );
    }
    assert!(
        engine
            .player_view_action_for_command(&mut projection, A, &command(own))
            .is_ok()
    );
    // A forged offer cannot use a public foreign or face-down exile handle.
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: A,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    let original = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let own_handle = projection.issued_handle(own).unwrap();
    for object in [foreign, face_down] {
        let other = projection.issued_handle(object).unwrap();
        let mut forged = original.view().clone();
        let offer = forged
            .actions
            .iter_mut()
            .find(|offer| {
                offer.kind == crate::VisibleActionKind::ActivateAbility
                    && offer.source == Some(own_handle)
            })
            .unwrap();
        offer.source = Some(other);
        let error = crate::PlayerView::from_parts(
            engine.card_pack(),
            engine.match_id(),
            original.projection_epoch(),
            forged,
            original.recipient().clone(),
            (
                original.text_recipes().clone(),
                original.trigger_text_recipes().clone(),
            ),
            original.decision_parent(),
        )
        .unwrap_err();
        assert_eq!(
            error,
            crate::PlayerViewError::InconsistentFact("offer.ability_source")
        );
    }
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(&mut engine, A, command(own));
    driver.resolve(&mut engine);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
}
