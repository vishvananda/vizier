use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::state::{ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};
use crate::{AbilityActivation, CardPack, MagicCommand};
use vizier_core::{MatchId, PlayerId};

const ATOG: &str = "00000000-0000-4000-8000-000000000981";
const FODDER: &str = "00000000-0000-4000-8000-000000000982";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000981","name":"Atog","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Atog","oracle_text":"Sacrifice an artifact: This creature gets +2/+2 until end of turn.","power":"1","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000982","name":"Public Cost Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
);

#[test]
fn crew_cost_selection_keeps_exact_public_history_without_a_private_grant() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000985","name":"Public Crew Vehicle","layout":"normal","mana_cost":"{0}","type_line":"Artifact — Vehicle","oracle_text":"Crew 1","keywords":["Crew"],"power":"4","toughness":"4"}
{"oracle_id":"00000000-0000-4000-8000-000000000986","name":"Later Resolution Selection","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Amass Orcs 1."}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{source}")).unwrap();
    let definition = pack.abilities(pack.id_for_name("Public Crew Vehicle").unwrap())[0].clone();
    let later_choice = pack.abilities(pack.id_for_name("Later Resolution Selection").unwrap())[0]
        .resolution_object_choice
        .clone();
    assert!(later_choice.is_some());
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [97; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [ZoneKind::Battlefield, ZoneKind::Hand]
                .map(|zone| crate::PuzzleCard {
                    definition: fodder,
                    owner: PlayerId(1),
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .into(),
        },
    )
    .unwrap();
    let pilot = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let private = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FODDER);
    let chosen = StackChoices {
        ordered_objects: vec![ObjectReference::Live(pilot)],
        ..Default::default()
    };
    assert!(public_cost_selection(
        &engine,
        None,
        &definition,
        &chosen,
        None
    ));
    for selections in [
        vec![],
        vec![ObjectReference::Live(pilot); 2],
        vec![ObjectReference::Live(private)],
        vec![ObjectReference::Live(vizier_core::ObjectId::from_parts(
            u32::MAX,
            1,
        ))],
    ] {
        let mut denied = chosen.clone();
        denied.ordered_objects = selections;
        assert!(!public_cost_selection(
            &engine,
            None,
            &definition,
            &denied,
            None
        ));
    }
    let mut later = definition.clone();
    later.resolution_object_choice = later_choice;
    assert!(!public_cost_selection(&engine, None, &later, &chosen, None));
    let mut mixed = definition.clone();
    mixed.additional_costs.extend(
        engine
            .pack
            .abilities(engine.pack.id_for_oracle(ATOG).unwrap())[0]
            .additional_costs
            .clone(),
    );
    assert!(!public_cost_selection(&engine, None, &mixed, &chosen, None));
    let mut zero = definition.clone();
    zero.additional_costs = vec![
        vizier_content_magic::AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: 0,
            exclude_source: false,
        },
    ];
    assert!(!public_cost_selection(&engine, None, &zero, &chosen, None));
    // Current control is not a historical cost's authority check.
    let mut changed = engine.clone();
    let ObjectRole::Permanent(permanent) =
        &mut changed.state.objects_mut().get_mut(pilot).unwrap().role
    else {
        panic!("pilot")
    };
    permanent.base_controller = PlayerId(2);
    assert!(public_cost_selection(
        &changed,
        None,
        &definition,
        &chosen,
        None
    ));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            pilot,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(501),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(997)),
            vec![crate::state::MagicEventKind::ZoneChanged(batch)]
        ),
        crate::MagicOutcome::Committed(_)
    ));
    // The original occurrence resumes only to its own public snapshot, never
    // to the successor card. A private snapshot cannot acquire this grant.
    assert!(public_cost_selection(
        &engine,
        None,
        &definition,
        &chosen,
        None
    ));
    let retained = engine.state.last_known.latest_for(pilot).unwrap();
    for scope in [
        VisibilityScope::Private,
        VisibilityScope::Players(vec![PlayerId(1)]),
    ] {
        let mut denied = engine.clone();
        std::sync::Arc::make_mut(&mut denied.state.last_known)
            .edit(retained, |snapshot| snapshot.visibility = scope);
        assert!(!public_cost_selection(
            &denied,
            None,
            &definition,
            &chosen,
            None
        ));
    }
}

#[test]
fn amass_selection_grants_only_one_public_controlled_army_occurrence() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000983","name":"Public Army Selection","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Amass Orcs 1."}
{"oracle_id":"00000000-0000-4000-8000-000000000984","name":"Public Army","layout":"normal","mana_cost":"{0}","type_line":"Creature — Army","oracle_text":"","power":"2","toughness":"2"}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{source}")).unwrap();
    let army = pack.id_for_name("Public Army").unwrap();
    let ordinary = pack.id_for_oracle(FODDER).unwrap();
    let definition = pack.abilities(pack.id_for_name("Public Army Selection").unwrap())[0].clone();
    let cards = [
        (army, PlayerId(1), ZoneKind::Battlefield),
        (army, PlayerId(2), ZoneKind::Battlefield),
        (army, PlayerId(1), ZoneKind::Hand),
        (ordinary, PlayerId(1), ZoneKind::Battlefield),
    ]
    .map(|(definition, owner, zone)| crate::PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    let mut engine = MagicEngine::new_puzzle(
        MatchId([99; 16]),
        [99; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: cards.into(),
        },
    )
    .unwrap();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let chosen = *battlefield
        .iter()
        .find(|id| {
            engine.card_definition(**id) == Some(army)
                && engine.controller(**id) == Some(PlayerId(1))
        })
        .unwrap();
    let mut choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(chosen)],
        ..Default::default()
    };
    let permitted = |engine: &MagicEngine, choices: &StackChoices| {
        crate::game::amass::public_spell_selection(engine, &definition, choices, PlayerId(1))
    };
    assert!(permitted(&engine, &choices));
    for object in battlefield
        .iter()
        .copied()
        .filter(|id| *id != chosen)
        .chain(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .iter()
                .copied(),
        )
    {
        choices.ordered_objects = vec![ObjectReference::Live(object)];
        assert!(!permitted(&engine, &choices));
    }
    choices.ordered_objects = vec![ObjectReference::Live(chosen); 2];
    assert!(!permitted(&engine, &choices));
    choices.ordered_objects.clear();
    assert!(!permitted(&engine, &choices));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            chosen,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(500),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(997)),
            vec![crate::state::MagicEventKind::ZoneChanged(batch)]
        ),
        crate::MagicOutcome::Committed(_)
    ));
    let retained = engine.state.last_known.latest_for(chosen).unwrap();
    choices.ordered_objects = vec![ObjectReference::LastKnown(retained)];
    assert!(permitted(&engine, &choices));
    for scope in [
        VisibilityScope::Private,
        VisibilityScope::Players(vec![PlayerId(1)]),
    ] {
        let mut denied = engine.clone();
        std::sync::Arc::make_mut(&mut denied.state.last_known)
            .edit(retained, |snapshot| snapshot.visibility = scope);
        assert!(!permitted(&denied, &choices));
    }
    let mut unrelated = definition.clone();
    unrelated.programs.resolution = None;
    assert!(!crate::game::amass::public_spell_selection(
        &engine,
        &unrelated,
        &choices,
        PlayerId(1)
    ));
}

#[test]
fn public_cost_selection_requires_the_typed_count_and_public_snapshot_grant() {
    super::escape::tests::escape_public_payment_requires_exact_cast_cost_and_other_card_snapshot();
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [ATOG, FODDER]
            .map(|oracle| crate::PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([98; 16]), [98; 32], pack, &setup).unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, ATOG);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let definition = engine
        .effective_activated_ability_definition(source, 0)
        .unwrap()
        .clone();
    let mut choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(fodder)],
        ..Default::default()
    };
    assert!(public_cost_selection(
        &engine,
        None,
        &definition,
        &choices,
        None
    ));
    choices.ordered_objects.push(ObjectReference::Live(fodder));
    assert!(!public_cost_selection(
        &engine,
        None,
        &definition,
        &choices,
        None
    ));
    choices.ordered_objects.clear();
    assert!(!public_cost_selection(
        &engine,
        None,
        &definition,
        &choices,
        None
    ));
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let crate::MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("cost choice: {outcome:?}")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![fodder],
                ..Default::default()
            }),
        },
    );
    let retained = engine.state.last_known.latest_for(fodder).unwrap();
    choices.ordered_objects = vec![ObjectReference::LastKnown(retained)];
    assert!(public_cost_selection(
        &engine,
        None,
        &definition,
        &choices,
        None
    ));
    for scope in [
        VisibilityScope::Private,
        VisibilityScope::Players(vec![PlayerId(1)]),
    ] {
        let mut denied = engine.clone();
        std::sync::Arc::make_mut(&mut denied.state.last_known)
            .edit(retained, |snapshot| snapshot.visibility = scope);
        assert!(!public_cost_selection(
            &denied,
            None,
            &definition,
            &choices,
            None
        ));
        assert!(denied.semantic_reference_graph(PlayerId(2)).is_err());
    }
    let successor = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, FODDER);
    // A cost type does not confer permission on a private hand occurrence.
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            successor,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let hidden = batch.transitions[0].successors[0].object.id;
    let event = crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(997)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(997)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: crate::state::MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_batch(&mut engine.state, &[event]).unwrap();
    choices.ordered_objects = vec![ObjectReference::Live(hidden)];
    assert!(!public_cost_selection(
        &engine,
        None,
        &definition,
        &choices,
        None
    ));
}
