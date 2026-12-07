//! Recipient impact: the runner composes the existing whole-payment owner.
//! foundation.discovery.0fe301a158bb is native back-face cost conformance;
//! frozen discovery replay audits both serialized recipients and independent
//! roots. No recipient representation changes. These assertions call the
//! runner's actual planner, including decline and additional-object choices.
//! foundation.discovery.03c1bd8c1463 checks cast admission with a multi-mode
//! source: native admission and recipient offers use the same existence
//! query, without requiring automatic payment ranking to finish. Its frozen
//! replay covers both serialized recipients and independent roots.
use super::*;

#[path = "../../../examples/support/discovery_payment.rs"]
mod discovery_payment;

fn back_face_fixture(mana: &str) -> (Fixture, Driver) {
    let cards = format!(
        "{}\n{}",
        include_str!("../../../../../fixtures/cards/foundation-modal-dfc.jsonl"),
        include_str!("../../../../../fixtures/cards/vertical-slice.jsonl"),
    );
    let pack = CardPack::from_json_lines(&cards).expect("fixture pack");
    let mut fixture = Fixture::with_pack(pack, &["Generic Guard // Generic Spark"], &[mana]);
    let mut driver = Driver::new();
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let object = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::PlayBackFace { object },
        String::new(),
    );
    let MagicOutcome::Suspended(target) = outcome else {
        panic!("back-face target: {outcome:?}")
    };
    let outcome = driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        target
            .choose_single(crate::Target::Player(PlayerId(2)))
            .expect("target"),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    (fixture, driver)
}

fn commit_plan(
    fixture: &mut Fixture,
    driver: &mut Driver,
    view: &PlayerView,
    mut projection: ViewerProjection,
) {
    let before = fixture.engine.serialization_record();
    let planned = discovery_payment::plan_payment(&fixture.engine.pack, view, [7; 32], 100_000)
        .expect("discovery plan");
    assert!(!planned.truncated);
    assert_eq!(fixture.engine.serialization_record(), before);
    let action = planned.action.expect("whole payment");
    assert!(matches!(action.kind, SimulationActionKind::Pay(_)));
    let (_, command) = fixture
        .engine
        .player_view_dispatch(
            &mut projection,
            &action,
            vizier_core::ActorId(101),
            vizier_core::ClientCommandId(driver.next_command),
        )
        .expect("recipient payment binding");
    driver.commit(&mut fixture.engine, PlayerId(1), command);
}

pub(super) fn back_face_payment_uses_whole_plan_without_a_prefix_preview() {
    let (mut fixture, mut driver) = back_face_fixture("Mountain");
    assert!(matches!(
        fixture.quote(&[]),
        Err(SimulationError::InvalidAction)
    ));
    let (view, projection) = fixture.view_with_projection();
    assert!(view.view().payment.as_ref().unwrap().sacrifices.is_empty());
    commit_plan(&mut fixture, &mut driver, &view, projection);
    driver.resolve(&mut fixture.engine);
    assert_eq!(fixture.engine.project(PlayerId(1)).players[1].life, 19);
}

pub(super) fn back_face_declines_when_only_the_front_face_cost_is_payable() {
    let (fixture, _) = back_face_fixture("Forest");
    let before = fixture.engine.serialization_record();
    let planned =
        discovery_payment::plan_payment(&fixture.engine.pack, &fixture.view(), [7; 32], 100_000)
            .expect("unpayable is a decline");
    assert!(planned.action.is_none());
    assert!(!planned.truncated);
    assert_eq!(fixture.engine.serialization_record(), before);
}

pub(super) fn additional_object_choices_still_complete_before_whole_payment() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000711","name":"Sacrifice owner","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{1}, Sacrifice two creatures: You gain 3 life."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000714","name":"Body","layout":"normal","mana_cost":"{W}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
    )).expect("cost pack");
    let mut fixture = Fixture::with_pack(pack, &[], &["Sacrifice owner", "Body", "Body", "Forest"]);
    fixture.activate("Sacrifice owner");
    let (view, projection) = fixture.view_with_projection();
    assert_eq!(view.view().payment.as_ref().unwrap().sacrifices.len(), 2);
    let mut driver = Driver::new();
    commit_plan(&mut fixture, &mut driver, &view, projection);
    assert_eq!(fixture.engine.project(PlayerId(1)).battlefield.len(), 2);
    driver.resolve(&mut fixture.engine);
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 23);
}

pub(super) fn generic_multimode_source_does_not_hide_payable_cast() {
    let cards = format!(
        "{}\n{}\n{}",
        include_str!("../../../../../fixtures/cards/vertical-slice.jsonl"),
        r#"{"oracle_id":"d962d03a-9fd2-4efa-88e2-745526783c71","name":"Generic Discovery Giant","layout":"normal","mana_cost":"{4}{W}","type_line":"Creature — Giant","power":"3","toughness":"3","oracle_text":""}"#,
        r#"{"oracle_id":"d962d03a-9fd2-4efa-88e2-745526783c72","name":"Generic Flexible Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{1}, {T}: Add one mana of any color.","produced_mana":["B","C","G","R","U","W"]}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("fixture pack");
    let mut unpayable = Fixture::with_pack(
        pack.clone(),
        &["Generic Discovery Giant"],
        &[
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Generic Flexible Land",
        ],
    );
    assert!(
        !unpayable
            .engine
            .semantic_legal_actions(128)
            .expect("actions")
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Cast(_))),
        "filtering for white consumes mana and cannot pay the five-mana cost"
    );
    let object = unpayable
        .engine
        .objects_in(unpayable.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    assert_eq!(
        driver.submit(
            &mut unpayable.engine,
            PlayerId(1),
            MagicCommand::CastSpell { object },
            String::new()
        ),
        MagicOutcome::Rejected(crate::CommandRejection::CannotPay)
    );
    let mut fixture = Fixture::with_pack(
        pack,
        &["Generic Discovery Giant"],
        &[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Generic Flexible Land",
        ],
    );
    let actions = fixture
        .engine
        .semantic_legal_actions(128)
        .expect("native legal actions");
    let action = actions
        .actions
        .iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .expect("the affordable creature is a legal cast");
    let (native_meta, native) = fixture
        .engine
        .semantic_dispatch(
            action,
            vizier_core::ActorId(1),
            vizier_core::ClientCommandId(1),
        )
        .expect("native action binding");
    let (_, mut projection) = fixture.view_with_projection();
    let issued = fixture
        .engine
        .player_view_action_for_command(&mut projection, PlayerId(1), &native)
        .expect("player view issues the affordable cast");
    let (bound_meta, bound) = fixture
        .engine
        .player_view_dispatch(
            &mut projection,
            &issued,
            vizier_core::ActorId(1),
            vizier_core::ClientCommandId(1),
        )
        .expect("issued action returns to the same native command");
    assert_eq!(bound, native);
    assert_eq!(bound_meta, native_meta);
    let MagicOutcome::SuspendedPayment(payment) = fixture.engine.submit(bound_meta, bound) else {
        panic!("an affordable cast should reach payment");
    };
    let (view, projection) = fixture.view_with_projection();
    let mut driver = Driver::new();
    assert_eq!(
        view.view()
            .payment
            .as_ref()
            .expect("recipient payment")
            .sources
            .len(),
        payment.sources.len()
    );
    // A legal payment can be returned before exhaustive ranking finishes.
    // Admission needs existence; the bounded planner may mark ranking truncated.
    let planned = discovery_payment::plan_payment(&fixture.engine.pack, &view, [7; 32], 100_000)
        .expect("recipient plan");
    let action = planned
        .action
        .expect("a valid payment despite bounded ranking");
    let mut projection = projection;
    let (_, command) = fixture
        .engine
        .player_view_dispatch(
            &mut projection,
            &action,
            vizier_core::ActorId(101),
            vizier_core::ClientCommandId(driver.next_command),
        )
        .expect("recipient payment binding");
    driver.commit(&mut fixture.engine, PlayerId(1), command);
    driver.resolve(&mut fixture.engine);
    assert!(
        fixture
            .engine
            .project(PlayerId(1))
            .battlefield
            .iter()
            .any(|permanent| permanent.definition
                == crate::VisiblePermanentDefinition::Card(
                    fixture
                        .engine
                        .pack
                        .id_for_name("Generic Discovery Giant")
                        .expect("giant")
                ))
    );
}
