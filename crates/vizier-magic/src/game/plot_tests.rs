//! Plot's special action, exact-incarnation permission and observed trigger.
use super::test_support::{CARDS, object_in, recipient_truth};
use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use super::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, ManaAbilityActivation,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup, ViewerProjection, VisibleActionKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007170";

fn setup(text: &str) -> (MagicEngine, Driver, ObjectId) {
    let source = format!(
        r#"{{"oracle_id":"{SUBJECT}","name":"Generic Plot Subject","layout":"normal","mana_cost":"{{7}}{{U}}","type_line":"Creature — Beast","power":"4","toughness":"4","oracle_text":"{text}","keywords":["Plot"]}}"#
    );
    let engine = engine_with_card_source_and_opening(
        MatchId(*b"plot-runtime-001"),
        &source,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    (engine, Driver::new(), card)
}

pub(crate) fn plot_is_a_special_action_and_permission_is_turn_owner_and_incarnation_bound() {
    plot_offer_does_not_borrow_an_unspent_mana_ability();
    let (mut engine, mut driver, card) = setup("Plot {0}");
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut mutant = (*engine.pack.abilities(engine.card_definition(card).unwrap())[0]).clone();
    assert!(super::plot::is_hand_action(&mutant));
    mutant.active_zones.zones = vec![vizier_content_magic::AbilityZone::Battlefield];
    assert!(!super::plot::is_hand_action(&mutant));
    mutant.active_zones.zones = vec![vizier_content_magic::AbilityZone::Hand];
    mutant.activation.as_mut().unwrap().taps_source = true;
    assert!(!super::plot::is_hand_action(&mutant));
    assert_eq!(super::plot::hand_action_ordinals(&engine, a, card), [0]);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: card,
                ability_ordinal: 0,
            },
        },
    );
    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    assert_ne!(card, exiled);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(a).unwrap().turn_usage.spells_cast.get(), 0);
    assert!(!super::plot::can_cast(&engine, a, exiled));
    driver.rejected(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: exiled },
        CommandRejection::NotInHand,
    );
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(super::plot::can_cast(&engine, a, exiled));
    assert!(!super::plot::can_cast(&engine, b, exiled));
    let mut departed = engine.clone();
    move_to_zone(
        &mut departed,
        exiled,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        100,
    );
    let returned = *departed
        .objects_in(departed.location(ZoneKind::Hand, Some(a)))
        .last()
        .unwrap();
    move_to_zone(
        &mut departed,
        returned,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    let reexiled = departed.objects_in(departed.location(ZoneKind::Exile, None))[0];
    assert!(!super::plot::can_cast(&departed, a, reexiled));
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: exiled });
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    let ordinary = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    move_to_zone(
        &mut engine,
        ordinary,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        100,
    );
    let ordinary = *engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .last()
        .unwrap();
    assert!(!super::plot::can_cast(&engine, a, ordinary));
}

pub(crate) fn becoming_plotted_triggers_once_and_ordinary_exile_does_not() {
    let (mut engine, mut driver, card) =
        setup("When this card becomes plotted, it deals 2 damage to any target.\\nPlot {0}");
    let a = PlayerId(1);
    let b = PlayerId(2);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: card,
                ability_ordinal: 1,
            },
        },
    );
    let decision = engine
        .pending_target_decision()
        .expect("plot trigger targets");
    driver.next_command = engine.pending_command_id().expect("trigger command").0;
    driver.commit(
        &mut engine,
        a,
        decision
            .choose_single(super::Target::Player(b))
            .expect("player target"),
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(b).unwrap().life.get(), 18);
    assert!(engine.stack_objects().is_empty());
    let ordinary = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    move_to_zone(
        &mut engine,
        ordinary,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        100,
    );
    assert!(engine.stack_objects().is_empty());
    assert!(engine.pending_target_decision().is_none());
}

pub(crate) fn library_choice_shows_only_the_inspected_prefix_and_can_be_declined() {
    let source = format!(
        r#"{{"oracle_id":"{SUBJECT}","name":"Generic Plot Selection","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Look at the top three cards of your library. You may exile a nonland card from among them. If you do, it becomes plotted. Put the rest into your hand."}}"#
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"plot-choice-0001"),
        &source,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let mut driver = Driver::new();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: card });
    driver.pass_holder(&mut engine);
    let super::MagicOutcome::SuspendedObjectChoice(pending) = driver.pass_holder(&mut engine)
    else {
        panic!("optional library choice");
    };
    let own = engine.project(a);
    let choice = own.object_choice.expect("visible plot choice");
    assert!(choice.cancelable);
    assert!(choice.prompt.contains("plot"));
    let looked = own
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(a))
        .unwrap();
    assert_eq!(looked.cards.len(), 3);
    let opponent = engine.project(b);
    assert!(opponent.object_choice.is_none());
    let hidden = opponent
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(a))
        .unwrap();
    assert!(hidden.cards.is_empty());
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::DecisionCancellation {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
        },
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(a)))
            .len(),
        4
    );
}

#[test]
fn concurrent_plot_permissions_do_not_offer_evoke_or_follow_reexile() {
    let (mut engine, mut driver, first) = setup("Plot {0}\\nEvoke {0}");
    let a = PlayerId(1);
    let second = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[1];
    for source in [first, second] {
        driver.commit(
            &mut engine,
            a,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
    }
    let plotted = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(plotted.len(), 2);
    let first = plotted[0];
    let second = plotted[1];
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    for card in [first, second] {
        assert!(super::plot::can_cast(&engine, a, card));
        assert!(!super::evoke::can_elect(&engine, card, a));
    }
    let mut departed = engine.clone();
    move_to_zone(
        &mut departed,
        first,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        100,
    );
    let returned = *departed
        .objects_in(departed.location(ZoneKind::Hand, Some(a)))
        .last()
        .unwrap();
    move_to_zone(
        &mut departed,
        returned,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    let reexiled = *departed
        .objects_in(departed.location(ZoneKind::Exile, None))
        .last()
        .unwrap();
    assert!(!super::plot::can_cast(&departed, a, reexiled));
    assert!(super::plot::can_cast(&departed, a, second));
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: second });
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 1);
    let ObjectRole::Spell(spell) = &engine.state.active_object(stack[0]).unwrap().role else {
        panic!("plotted spell");
    };
    assert!(!spell.choices.evoked);
    assert_eq!(
        spell.cast_via,
        crate::state::CastMethod::Alternative(super::plot::PLOT_CAST)
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
}

fn plot_offer_does_not_borrow_an_unspent_mana_ability() {
    const PLOT: &str = "00000000-0000-4000-8000-000000007171";
    let plot_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007171","name":"Generic Plot Subject","layout":"normal","mana_cost":"","type_line":"Creature — Beast","power":"4","toughness":"4","oracle_text":"Plot {G}","keywords":["Plot"]}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{plot_source}")).unwrap();
    let plot = pack.id_for_oracle(PLOT).unwrap();
    let forest = pack.id_for_oracle(super::test_support::FOREST).unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([171; 16]),
        [171; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: plot,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: forest,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .unwrap();
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PLOT);
    assert_plot_recipient_roots(&engine);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 1);
    let view = engine.project_with(&mut projection);
    let handle = projection.issued_handle(source).unwrap();

    assert!(!view.actions.iter().any(|offer| {
        offer.kind == VisibleActionKind::ActivateAbility
            && offer.source == Some(handle)
            && offer.ability_ordinal == Some(0)
    }));
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    assert_eq!(
        engine.player_view_action_for_command(&mut projection, PlayerId(1), &command),
        Err(crate::SimulationError::InvalidAction),
    );
    let mut driver = Driver::new();
    driver.rejected(
        &mut engine,
        PlayerId(1),
        command.clone(),
        CommandRejection::CannotPay,
    );
    let land = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        super::test_support::FOREST,
    );
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: land,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let view = engine.project_with(&mut projection);
    let offers = view
        .actions
        .iter()
        .filter(|offer| {
            offer.kind == VisibleActionKind::ActivateAbility
                && offer.source == Some(handle)
                && offer.ability_ordinal == Some(0)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        offers.len(),
        1,
        "Plot has one canonical special-action offer"
    );
    assert!(offers[0].auto_payment_sources.is_empty());
    assert_plot_recipient_roots(&engine);
    let issued = engine
        .player_view_action_for_command(&mut projection, PlayerId(1), &command)
        .expect("funded Plot is offered");
    let meta = driver.meta(&engine, PlayerId(1));
    let (bound_meta, bound) = engine
        .player_view_dispatch(&mut projection, &issued, meta.actor, meta.command_id)
        .expect("bind issued Plot action");
    assert_eq!(bound_meta, meta);
    assert_eq!(bound, command);
    driver.commit(&mut engine, PlayerId(1), bound);
    assert_plot_recipient_roots(&engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert!(
        engine
            .project_with(&mut projection)
            .actions
            .iter()
            .all(|offer| {
                offer.kind != VisibleActionKind::ActivateAbility || offer.source != Some(handle)
            })
    );
}

fn assert_plot_recipient_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([171; 16]),
            [171; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(engine, &graph),
        )
        .expect("independent Plot root");
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}
