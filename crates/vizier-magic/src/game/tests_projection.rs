use super::*;

const LAND_PERMISSION: &str = "00000000-0000-4000-8000-000000000176";
const LAND_PERMISSION_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Projection Land Bond","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"You may play any number of lands on each of your turns.\nWhenever you play a land, if it wasn't the first land you played this turn, this enchantment deals 1 damage to you."}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[],"produced_mana":["G"]}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);

#[test]
fn unlimited_land_permission_keeps_command_and_projection_in_agreement() {
    let pack = CardPack::from_json_lines(LAND_PERMISSION_CARDS).expect("land permission pack");
    let bond = pack
        .id_for_oracle(LAND_PERMISSION)
        .expect("land permission");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"land-permit-test"),
        [10; 32],
        pack,
        [
            (p1, vec![bond, forest, mountain]),
            (p2, vec![forest, mountain, forest]),
        ],
        3,
    )
    .expect("land permission engine");

    let bond = object_in(&engine, Some(p1), ZoneKind::Hand, LAND_PERMISSION);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: bond },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));

    let forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::PlayLand { object: forest },
    ));

    let mut projection = ViewerProjection::new(p1, 1);
    let view = engine.project_with(&mut projection);
    let mountain_handle = view
        .players
        .iter()
        .find(|player| player.id == p1)
        .and_then(|player| player.hand.iter().find(|card| card.definition == mountain))
        .expect("visible second land")
        .handle;
    let land_offers = view
        .actions
        .iter()
        .filter(|offer| offer.kind == crate::VisibleActionKind::PlayLand)
        .collect::<Vec<_>>();
    assert_eq!(land_offers.len(), 1);
    assert_eq!(land_offers[0].source, Some(mountain_handle));

    let mountain = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::PlayLand { object: mountain },
    ));
}

#[test]
fn dual_land_projects_each_mana_ability_as_a_distinct_offer() {
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000081","name":"Projection Tundra","layout":"normal","type_line":"Land — Plains Island"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000082","name":"Projection Blue Spell","layout":"normal","mana_cost":"{U}","type_line":"Creature — Fish","power":"1","toughness":"1"}"#,
    );
    let pack = CardPack::from_json_lines(cards).expect("dual projection pack");
    let tundra = pack.id_for_name("Projection Tundra").expect("dual land");
    let spell = pack
        .id_for_name("Projection Blue Spell")
        .expect("blue spell");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"dual-offers-test"),
        [9; 32],
        pack,
        [(p1, vec![tundra, spell]), (p2, vec![tundra, tundra])],
        2,
    )
    .expect("dual projection engine");
    let land = object_in(
        &engine,
        Some(p1),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000000081",
    );
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));

    let mut projection = ViewerProjection::new(p1, 1);
    let view = engine.project_with(&mut projection);
    let mana_actions = view
        .actions
        .iter()
        .filter(|offer| offer.kind == crate::VisibleActionKind::ActivateManaAbility)
        .collect::<Vec<_>>();
    assert_eq!(mana_actions.len(), 2);
    assert_eq!(
        mana_actions
            .iter()
            .filter_map(|offer| offer.ability_ordinal)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(mana_actions[0].source, mana_actions[1].source);
    assert_eq!(
        mana_actions
            .iter()
            .map(|offer| offer.label.as_str())
            .collect::<Vec<_>>(),
        vec!["Add {W}", "Add {U}"]
    );
    let cast_offer = view
        .actions
        .iter()
        .find(|offer| offer.kind == crate::VisibleActionKind::CastSpell)
        .expect("cast offer");
    assert_eq!(
        cast_offer.auto_payment_sources,
        vec![mana_actions[0].source.unwrap()]
    );

    let spell = object_in(
        &engine,
        Some(p1),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000000082",
    );
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("blue spell payment decision");
    };
    assert_eq!(
        payment
            .sources
            .iter()
            .map(|activation| activation.ability_ordinal)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(payment.sources[0].source, payment.sources[1].source);
    assert_eq!(
        engine
            .project_with(&mut projection)
            .payment
            .as_ref()
            .expect("visible payment")
            .sources
            .iter()
            .map(|offer| offer.ability_ordinal)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert_eq!(
        engine
            .project_with(&mut projection)
            .payment
            .expect("visible payment")
            .suggested_sources,
        vec![mana_actions[0].source.unwrap()],
    );
    committed(&engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    let land = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-000000000081",
    );
    assert!(matches!(
        &engine.state.objects().get(land).expect("dual land").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}

#[test]
fn selected_land_target_changes_the_projected_and_committed_autotap_plan() {
    const WILD_GROWTH: &str = "706ae742-1807-44b7-a4fa-f2e26f61519a";
    let cards = format!(
        "{LAND_PERMISSION_CARDS}\n{}",
        r#"{"oracle_id":"706ae742-1807-44b7-a4fa-f2e26f61519a","name":"Wild Growth","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an additional {G}.","keywords":["Enchant"],"produced_mana":["G"]}"#,
    );
    let pack = CardPack::from_json_lines(&cards).expect("autotap target pack");
    let bond = pack
        .id_for_oracle(LAND_PERMISSION)
        .expect("land permission");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let growth = pack.id_for_oracle(WILD_GROWTH).expect("Wild Growth");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"autotap-target01"),
        [12; 32],
        pack,
        [
            (p1, vec![bond, forest, forest, growth]),
            (p2, vec![forest; 4]),
        ],
        4,
    )
    .expect("autotap target engine");

    let bond = object_in(&engine, Some(p1), ZoneKind::Hand, LAND_PERMISSION);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: bond },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let first_forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::PlayLand {
            object: first_forest,
        },
    ));
    let second_forest = object_in(&engine, Some(p1), ZoneKind::Hand, FOREST);
    committed(&engine.submit(
        meta(&engine, p1, 5),
        MagicCommand::PlayLand {
            object: second_forest,
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 6), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 7), MagicCommand::PassPriority));
    let battlefield_forests = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(forest))
        .collect::<Vec<_>>();
    assert_eq!(battlefield_forests.len(), 2);

    let mut projection = ViewerProjection::new(p1, 1);
    let before = engine.project_with(&mut projection);
    let initial_source = before
        .actions
        .iter()
        .find(|offer| offer.kind == crate::VisibleActionKind::CastSpell)
        .expect("Wild Growth cast offer")
        .auto_payment_sources[0];
    let target = battlefield_forests
        .iter()
        .copied()
        .into_iter()
        .find(|object| projection.handle(*object) == initial_source)
        .expect("initial source object");
    let other = battlefield_forests
        .iter()
        .copied()
        .find(|object| *object != target)
        .expect("alternative Forest");

    let growth = object_in(&engine, Some(p1), ZoneKind::Hand, WILD_GROWTH);
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 8),
        MagicCommand::CastSpell { object: growth },
    ) else {
        panic!("Wild Growth target decision");
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 8),
        targets
            .choose_single(Target::Object(target))
            .expect("land target"),
    ) else {
        panic!("Wild Growth payment decision");
    };
    let after = engine.project_with(&mut projection);
    assert_eq!(
        after.payment.expect("projected payment").suggested_sources,
        vec![projection.handle(other)],
    );

    committed(&engine.submit(
        meta(&engine, p1, 8),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    let tapped = |object| {
        matches!(
            engine.state.objects().get(object).map(|state| &state.role),
            Some(ObjectRole::Permanent(permanent)) if permanent.tapped
        )
    };
    assert!(
        !tapped(target),
        "the chosen Wild Growth land stays untapped"
    );
    assert!(tapped(other), "autopay taps the alternative Forest");
}

#[test]
fn suspended_cast_commits_as_one_public_batch() {
    let mut engine = twin_spark_engine(20);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let land = object_in(&engine, Some(p1), ZoneKind::Hand, MOUNTAIN);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::PlayLand { object: land },
    ));
    let committed = engine.state.clone();
    let batch_count = engine.batches.len();
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, TWIN_SPARK);
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target decision");
    };
    assert_eq!(engine.state, committed);
    assert_eq!(engine.batches.len(), batch_count);
    let groups = vec![TargetSelection {
        group_id: targets.groups[0].id,
        targets: vec![Target::Player(p1), Target::Player(p2)],
        divisions: Vec::new(),
    }];
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups,
        },
    ) else {
        panic!("payment decision");
    };
    assert_eq!(engine.state, committed);
    assert_eq!(engine.batches.len(), batch_count);
    let outcome = engine.submit(
        meta(&engine, p1, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("cast commit");
    };
    assert_eq!(batch.base_revision, committed.revision);
    assert_eq!(batch.revision.0, committed.revision.0 + 1);
    assert_eq!(engine.batches.len(), batch_count + 1);
}

#[test]
fn projection_consumes_object_and_controlled_player_knowledge() {
    let mut engine = twin_spark_engine(20);
    let viewer = PlayerId(1);
    let opponent = PlayerId(2);
    let hidden = object_in(&engine, Some(opponent), ZoneKind::Hand, MOUNTAIN);
    let baseline = engine.project(viewer);
    assert!(
        baseline
            .players
            .iter()
            .find(|player| player.id == opponent)
            .expect("opponent")
            .hand
            .is_empty()
    );
    let game = engine.state.root_game;
    let knowledge_expiry = EventSeq(engine.state.next_event.0 + 10);
    let knowledge = engine
        .state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&viewer)
        .expect("viewer");
    knowledge.object_grants.push(ObjectKnowledgeGrant {
        id: KnowledgeGrantId(10),
        game,
        object: hidden,
        facts: KnowledgeMask(3),
        source: RulesSource::Rule(RuleTag(701)),
        created_at: Timestamp(0),
        duration: Duration::UntilEvent(knowledge_expiry),
    });
    engine.state.validate().expect("object knowledge");
    let searched = engine.project(viewer);
    assert_eq!(
        searched
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(opponent))
            .expect("opponent hand zone")
            .cards
            .len(),
        1
    );

    engine
        .state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&viewer)
        .expect("viewer")
        .controlled_player_grants
        .push(ControlledPlayerKnowledgeGrant {
            id: KnowledgeGrantId(11),
            game,
            player: opponent,
            source: RulesSource::Rule(RuleTag(720)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        });
    engine
        .state
        .validate()
        .expect("controlled-player knowledge");
    let controlled = engine.project(viewer);
    assert_eq!(
        controlled
            .players
            .iter()
            .find(|player| player.id == opponent)
            .expect("opponent")
            .hand
            .len(),
        2
    );
}

#[test]
fn hidden_region_epoch_rotates_every_issued_viewer_handle() {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"hidden-epoch-map"),
        [1; 32],
        pack,
        [(PlayerId(1), vec![mountain]), (PlayerId(2), vec![mountain])],
        1,
    )
    .expect("engine");
    let mut projection = ViewerProjection::new(PlayerId(1), 9);
    let first = engine.project_with(&mut projection);
    let old_handle = first.players[0].hand[0].handle;
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .and_then(|game| game.regions.get_mut(library.region))
        .expect("library")
        .identity_epoch += 1;

    let second = engine.project_with(&mut projection);
    let new_handle = second.players[0].hand[0].handle;
    assert_eq!(projection.epoch(), 10);
    assert_ne!(old_handle, new_handle);
    assert_eq!(projection.resolve(old_handle), None);
}
