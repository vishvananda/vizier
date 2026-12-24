use super::super::PaymentTransition;
use super::*;
use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::state::{ManaExpiry, ManaKind, ObjectReference, ZoneKind};
use crate::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationManaActivation, SimulationPaymentSelection, Target, ViewerProjection,
};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, PlayerId};

fn fixture(source: &str) -> (PaymentPosition, MagicView) {
    fixture_with_spell(source, "Sol Ring", None)
}

fn fixture_with_spell(
    source: &str,
    spell: &str,
    target: Option<Target>,
) -> (PaymentPosition, MagicView) {
    let pack = crate::CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let cards =
        [(spell, ZoneKind::Hand), (source, ZoneKind::Battlefield)].map(|(name, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    let mut engine = MagicEngine::new_puzzle(
        MatchId([197; 16]),
        [197; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards.to_vec(),
        },
    )
    .unwrap();
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object },
    );
    if let Some(target) = target {
        let MagicOutcome::Suspended(request) = outcome else {
            panic!("targeted spell must ask for its target");
        };
        outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(1),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            request.choose_single(target).unwrap(),
        );
    }
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
    let view = engine.project_with(&mut projection);
    let bindings = view
        .zones
        .iter()
        .flat_map(|zone| zone.cards.iter().map(|card| card.handle))
        .chain(
            view.players
                .iter()
                .flat_map(|player| player.hand.iter().map(|card| card.handle)),
        )
        .chain(view.battlefield.iter().map(|card| card.handle))
        .map(|handle| (AnalysisHandle(handle), projection.resolve(handle).unwrap()))
        .collect();
    (PaymentPosition::new(engine, 0, bindings), view)
}

#[test]
fn targets_with_identical_costs_have_the_same_payment_comparison() {
    let mut keys = Vec::new();
    for target in [PlayerId(1), PlayerId(2)] {
        let (root, view) =
            fixture_with_spell("Mountain", "Lightning Bolt", Some(Target::Player(target)));
        let pay = payment(&root, ManaKind::Red);
        keys.push(key(&root, &pay, &settled(&root, &pay), &view).expect("complete comparison"));
    }
    assert_eq!(keys[0], keys[1]);
}

#[test]
fn target_selection_retains_the_announced_payment_preview() {
    let mut fixture = Fixture::new(&["Lightning Bolt"], &["Mountain"]);
    let prepared_key = |fixture: &Fixture| {
        let view = fixture.view();
        let prepared = crate::prepare_recipient_interactions(
            &fixture.engine.pack,
            &view
                .recipient()
                .search_request(&fixture.decks, &[], 1, [6; 32]),
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("prepared interactions");
        prepared.payments[0]
            .comparison_key
            .expect("complete payment comparison")
    };
    let preview = prepared_key(&fixture);
    let object = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let submit = |engine: &mut MagicEngine, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(77),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let MagicOutcome::Suspended(targets) =
        submit(&mut fixture.engine, MagicCommand::CastSpell { object })
    else {
        panic!("target prompt");
    };
    let outcome = submit(
        &mut fixture.engine,
        targets.choose_single(Target::Player(PlayerId(2))).unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    assert_eq!(prepared_key(&fixture), preview);
}

fn payment(root: &PaymentPosition, mana: ManaKind) -> SimulationAction {
    let context = root.context().unwrap();
    let source = root
        .engine()
        .pending_payment()
        .unwrap()
        .sources
        .into_iter()
        .find(|source| source.mana_kind.is_none() || source.mana_kind == Some(mana.into()))
        .unwrap();
    SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pay(SimulationPaymentSelection {
            sources: vec![SimulationManaActivation {
                source: context.bound_object(source.source).unwrap(),
                ordinal: source.ability_ordinal,
                mana: source.mana_kind,
                sacrifice: None,
                counters_removed: source.counters_removed,
            }],
            ..Default::default()
        }),
    }
}

fn settled(root: &PaymentPosition, pay: &SimulationAction) -> PaymentPosition {
    match root.fork_after(pay, 4096).unwrap() {
        PaymentTransition::Complete { position, .. } => position,
        _ => panic!("fixture whole payment must complete"),
    }
}

#[test]
fn lotus_colors_with_equal_source_and_life_have_different_comparison_keys() {
    let (root, view) = fixture("Black Lotus");
    let green = payment(&root, ManaKind::Green);
    let blue = payment(&root, ManaKind::Blue);
    let green_after = settled(&root, &green);
    let blue_after = settled(&root, &blue);
    assert_eq!(
        green_after.engine().player(root.actor()).unwrap().life,
        blue_after.engine().player(root.actor()).unwrap().life
    );
    let green_key = key(&root, &green, &green_after, &view).expect("green comparison");
    let blue_key = key(&root, &blue, &blue_after, &view).expect("blue comparison");
    assert_ne!(green_key, blue_key);
}

#[test]
fn comparison_ignores_handle_renumbering_and_requires_permitted_identity() {
    let (root, mut view) = fixture("Black Lotus");
    let pay = payment(&root, ManaKind::Green);
    let expected = key(&root, &pay, &settled(&root, &pay), &view).unwrap();
    let bindings = root
        .root_bindings()
        .iter()
        .map(|(handle, object)| (AnalysisHandle(handle.0 + 100), *object))
        .collect();
    let renamed = PaymentPosition::new((*root.engine()).clone(), 0, bindings);
    for zone in &mut view.zones {
        for card in &mut zone.cards {
            card.handle += 100;
        }
    }
    for player in &mut view.players {
        for card in &mut player.hand {
            card.handle += 100;
        }
    }
    for card in &mut view.battlefield {
        card.handle += 100;
    }
    for card in &mut view.stack {
        card.handle += 100;
    }
    let pay = payment(&renamed, ManaKind::Green);
    let after = settled(&renamed, &pay);
    assert_eq!(key(&renamed, &pay, &after, &view), Some(expected));
    view.battlefield[0].lineage = 0;
    assert_eq!(key(&renamed, &pay, &after, &view), None);
}

#[test]
fn floating_metadata_keeps_unit_restrictions_riders_snow_expiry_and_identity() {
    let (root, view) = fixture("Forest");
    let bindings = Bindings::new(&root, &view).unwrap();
    let source = root
        .engine()
        .objects_in(root.engine().location(ZoneKind::Battlefield, None))[0];
    let unit = ManaUnit {
        kind: ManaKind::Green,
        amount: CheckedI64::new(1),
        source: ObjectReference::Live(source),
        produced_by: vizier_core::EventSeq(1),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    let digest = |unit: &ManaUnit| {
        let mut hash = CanonicalHasher::new(b"test-unit");
        bindings.unit(&mut hash, unit, root.engine()).unwrap();
        hash.finish()
    };
    let expected = digest(&unit);
    let mut changed = unit.clone();
    changed.snow = true;
    assert_ne!(digest(&changed), expected);
    changed = unit.clone();
    changed.expires = ManaExpiry::Turn;
    assert_ne!(digest(&changed), expected);
    changed = unit.clone();
    changed.amount = CheckedI64::new(2);
    assert_ne!(digest(&changed), expected);
    changed = unit.clone();
    changed
        .restrictions
        .push(crate::state::ManaRestrictionId(1));
    assert_ne!(digest(&changed), expected);
    changed = unit.clone();
    changed.riders.push(crate::state::ManaRiderId(1));
    assert_ne!(digest(&changed), expected);
    changed = unit;
    changed.produced_by = vizier_core::EventSeq(100);
    assert_eq!(
        digest(&changed),
        expected,
        "private event gaps are excluded"
    );
}

#[test]
fn unavailable_retained_mana_source_never_has_a_comparison_identity() {
    let (root, view) = fixture("Forest");
    let bindings = Bindings::new(&root, &view).unwrap();
    let unit = ManaUnit {
        kind: ManaKind::Green,
        amount: CheckedI64::new(1),
        source: ObjectReference::LastKnown(crate::state::LastKnownId::from_index(u32::MAX)),
        produced_by: vizier_core::EventSeq(1),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    let mut hash = CanonicalHasher::new(b"test-unavailable-unit");
    assert_eq!(bindings.unit(&mut hash, &unit, root.engine()), None);
}
