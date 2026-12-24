//! Frozen producer positions share one ordinary private payment proof.
use super::*;
use crate::game::test_support::Driver;
use vizier_core::ObjectId;

#[path = "recipient_preparation_scheduled_effect_tests.rs"]
mod scheduled;

#[path = "recipient_preparation_interception_effect_tests.rs"]
mod interceptions;

pub(super) struct Board {
    pub(super) fixture: Fixture,
    pub(super) driver: Driver,
}

pub(super) fn board(hidden: &str, cards: &[(&str, PlayerId, ZoneKind)]) -> Board {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut rows = vec![
        card("Fog", PlayerId(1), ZoneKind::Hand),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    rows.extend(
        cards
            .iter()
            .map(|(name, owner, zone)| card(name, *owner, *zone)),
    );
    rows.extend((0..40).map(|_| card("Forest", PlayerId(1), ZoneKind::Library)));
    rows.extend((0..40).map(|_| card(hidden, PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, rows);
    for player in fixture
        .engine
        .state
        .instances
        .get_mut(fixture.engine.state.root_game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    let mut driver = Driver::new();
    driver.next_command = 100;
    Board { fixture, driver }
}

impl Board {
    pub(super) fn object(&self, name: &str, zone: ZoneKind) -> ObjectId {
        let owner = matches!(
            zone,
            ZoneKind::Hand | ZoneKind::Library | ZoneKind::Graveyard
        )
        .then_some(PlayerId(1));
        self.fixture
            .engine
            .objects_in(self.fixture.engine.location(zone, owner))
            .iter()
            .copied()
            .find(|id| {
                self.fixture.engine.card_definition(*id)
                    == self.fixture.engine.pack.id_for_name(name)
            })
            .unwrap_or_else(|| panic!("{name} in {zone:?}"))
    }

    pub(super) fn activate_target(&mut self, source: ObjectId, target: crate::Target) {
        let outcome = self.driver.submit(
            &mut self.fixture.engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("activation target: {outcome:?}")
        };
        self.driver.commit(
            &mut self.fixture.engine,
            PlayerId(1),
            choice.choose_single(target).unwrap(),
        );
    }

    pub(super) fn resolve(&mut self) {
        self.driver.resolve(&mut self.fixture.engine);
    }

    /// Every producer must leave the same exact ordinary payment available.
    /// Setup may be unlimited; this proof and the authoritative command are not.
    pub(super) fn payment(mut self) -> (crate::PlayerView, crate::SimulationDecision) {
        for player in self
            .fixture
            .engine
            .state
            .instances
            .get_mut(self.fixture.engine.state.root_game)
            .unwrap()
            .players
            .values_mut()
        {
            player.unlimited_mana = false;
        }
        let lotus = self.object("Black Lotus", ZoneKind::Battlefield);
        let source = self
            .fixture
            .engine
            .available_mana_abilities(PlayerId(1))
            .into_iter()
            .find(|source| {
                source.source == lotus && source.mana_kind == Some(ManaKind::Green.into())
            })
            .unwrap();
        self.driver.commit(
            &mut self.fixture.engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation: source },
        );
        self.fixture.cast("Fog");
        let (view, mut projection) = self.fixture.view_with_projection();
        let graph = view.recipient().graph();
        assert!(
            !graph.effects.is_empty(),
            "actual producer must retain its effect"
        );
        let facts = RecipientPaymentFacts::from_view(
            self.fixture.engine.card_pack(),
            graph,
            view.recipient().knowledge(),
            view.recipient().rights(),
        )
        .unwrap();
        let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
            MatchId([97; 16]),
            [97; 32],
            self.fixture.engine.card_pack().clone(),
            graph,
            &facts,
        )
        .expect("effect cost root");
        let rebound = crate::HypotheticalPosition::new(root, 97, bindings)
            .into_semantic_position()
            .unwrap()
            .references(PlayerId(1))
            .unwrap();
        assert_eq!(rebound.effects, graph.effects);
        assert_eq!(rebound.stack, graph.stack);
        assert_eq!(rebound.snapshots, graph.snapshots);
        assert_eq!(rebound.battlefield, graph.battlefield);
        let before = self.fixture.engine.serialization_record();
        let request = view
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [97; 32]);
        let limits = PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        };
        let prepared = prepare_recipient_interactions(
            self.fixture.engine.card_pack(),
            &request,
            view.view(),
            limits,
        )
        .expect("effect preparation");
        let plan = prepared
            .payments
            .into_iter()
            .find_map(|offer| offer.report.ok()?.plan)
            .expect("Fog payment");
        let picks = vec![view.view().payment.as_ref().unwrap().floating[0].id];
        let prefix = prepare_recipient_payment_prefix(
            self.fixture.engine.card_pack(),
            &request,
            view.view(),
            &picks,
            limits,
        )
        .expect("effect selected prefix");
        assert!(prefix.selected.remaining.is_empty());
        let whole = plan_recipient_payment_with_picks(
            self.fixture.engine.card_pack(),
            &request,
            view.view(),
            &picks,
            limits,
        )
        .unwrap()
        .plan
        .unwrap();
        assert_eq!(whole.life_after, plan.life_after);
        assert_eq!(self.fixture.engine.serialization_record(), before);
        let (meta, command) = self
            .fixture
            .engine
            .player_view_dispatch(
                &mut projection,
                &whole.decision.steps[0],
                vizier_core::ActorId(1),
                vizier_core::ClientCommandId(999),
            )
            .expect("issued effect payment");
        let outcome = self.fixture.engine.submit(meta, command);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "effect Pay: {outcome:?}"
        );
        assert_eq!(
            self.fixture.engine.player(PlayerId(1)).unwrap().life.get(),
            whole.life_after
        );
        (view, whole.decision)
    }
}
