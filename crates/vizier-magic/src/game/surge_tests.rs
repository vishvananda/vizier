use super::*;
use crate::MagicCommand;
use crate::game::test_support::{self, Driver};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{CastMethod, ObjectRole, TeamId, TeamParticipation, TeamState, ZoneKind};
use crate::{SemanticLocation, SemanticRegionHandle, ViewerProjection, VisibleActionKind};
use vizier_core::{Hash256, MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000007117";
pub(crate) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007117","name":"Generic Surge Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Surge {0}","power":"2","toughness":"2","keywords":["Surge"]}"#;

fn game() -> (MagicEngine, ObjectId) {
    let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
        MatchId(*b"surge-runtime001"),
        &format!("{}\n{SOURCE}", test_support::CARDS),
        &[SUBJECT],
        &[],
    );
    test_support::move_to_zone(
        &mut engine,
        objects[0],
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        999,
    );
    let subject = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    (engine, subject)
}

pub(crate) fn friendly_casts_unlock_cost_but_opponents_and_previous_turn_do_not() {
    let (mut engine, subject) = game();
    assert!(!can_elect(&engine, subject, A));
    let game_id = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game_id)
        .unwrap()
        .players
        .get_mut(&B)
        .unwrap()
        .turn_usage
        .spells_cast = 1.into();
    assert!(!can_elect(&engine, subject, A));
    engine
        .state
        .instances
        .get_mut(game_id)
        .unwrap()
        .teams
        .insert(
            TeamId(1),
            TeamState {
                id: TeamId(1),
                members: vec![A, B],
                participation: TeamParticipation::Playing,
                starting_shared_life: None,
                shared_life: None,
                counters: std::collections::BTreeMap::default(),
                designations: Vec::new(),
            },
        );
    assert!(can_elect(&engine, subject, A));
    engine
        .state
        .instances
        .get_mut(game_id)
        .unwrap()
        .teams
        .clear();
    let usage = &mut engine
        .state
        .instances
        .get_mut(game_id)
        .unwrap()
        .players
        .get_mut(&A)
        .unwrap()
        .turn_usage;
    usage.previous_turn_spells_cast = 1.into();
    assert!(!can_elect(&engine, subject, A));
    engine
        .state
        .instances
        .get_mut(game_id)
        .unwrap()
        .players
        .get_mut(&A)
        .unwrap()
        .turn_usage
        .spells_cast = 1.into();
    assert!(can_elect(&engine, subject, A));
    assert!(
        crate::state::validate_stack_choices(&StackChoices {
            surged: true.into(),
            evoked: true,
            ..Default::default()
        })
        .is_err()
    );
}

pub(crate) fn elected_and_ordinary_casts_retain_provenance_through_roots_and_replay() {
    for surged in [false, true] {
        let pack = crate::CardPack::from_json_lines(SOURCE).unwrap();
        let card = pack.id_for_oracle(SUBJECT).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"surge-replay0001"),
            [41; 32],
            pack,
            [(A, vec![card; 12]), (B, vec![card; 12])],
            7,
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let prelude = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        assert!(!can_elect(&engine, prelude, A));
        driver.commit(&mut engine, A, MagicCommand::CastSpell { object: prelude });
        driver.resolve(&mut engine);
        let subject = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
        assert_roots(&engine);
        let meta = driver.meta(&engine, A);
        let MagicOutcome::SuspendedModes(decision) =
            engine.submit(meta, MagicCommand::CastSpell { object: subject })
        else {
            panic!("surge alternative-cost election");
        };
        driver.checkpoint(&engine);
        assert_roots(&engine);
        driver.commit(
            &mut engine,
            A,
            decision
                .choose_modes(vec![ModeId(if surged { 2 } else { 1 })])
                .unwrap(),
        );
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack[0]).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.surged.is_paid(), surged);
        assert_eq!(
            spell.cast_via,
            if surged {
                CastMethod::Alternative(RULE)
            } else {
                CastMethod::Normal
            }
        );
        assert_roots(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_roots(&engine);
        driver.finish_turn(&mut engine);
        assert!(!eligible(&engine, A), "a prior turn does not enable surge");
    }
}

pub(crate) fn surge_in_hand_is_cast_only_not_an_activated_action() {
    let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield(
        MatchId(*b"surge-project-01"),
        &format!("{}\n{SOURCE}", test_support::CARDS),
        &[SUBJECT],
        &[],
    );
    driver.enter_main(&mut engine);
    test_support::move_to_zone(
        &mut engine,
        objects[0],
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        999,
    );
    let subject = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    let mut projection = ViewerProjection::for_player_view(A, 1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: A,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("Surge player view");
    let handle = projection.issued_handle(subject).expect("hand handle");
    assert!(view.view().actions.iter().any(|offer| {
        offer.kind == VisibleActionKind::CastSpell && offer.source == Some(handle)
    }));
    assert!(!view.view().actions.iter().any(|offer| {
        offer.kind == VisibleActionKind::ActivateAbility && offer.source == Some(handle)
    }));
}

use crate::game::test_support::assert_recipient_roots as assert_roots;
