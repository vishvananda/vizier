use super::*;
use crate::game::test_support::Driver;
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PlayerView, ViewerProjection};
use std::collections::BTreeMap;
use vizier_core::{Hash256, MatchId, PlayerId};

pub(super) struct Fixture {
    pub(super) engine: MagicEngine,
    pub(super) decks: BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>,
    pub(super) driver: Driver,
}
impl Fixture {
    pub(super) fn new(hand: &[&str], battlefield: &[&str]) -> Self {
        let pack = CardPack::from_artifact(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cardpacks/unlimited-playtest.vzc"
        )))
        .expect("pack");
        Self::with_pack(pack, hand, battlefield)
    }
    pub(super) fn with_pack(pack: CardPack, hand: &[&str], battlefield: &[&str]) -> Self {
        let cards: Vec<_> = hand
            .iter()
            .map(|name| (*name, PlayerId(1), ZoneKind::Hand))
            .chain(
                battlefield
                    .iter()
                    .map(|name| (*name, PlayerId(1), ZoneKind::Battlefield)),
            )
            .collect();
        Self::with_zones(pack, &cards)
    }
    fn with_zones(pack: CardPack, specification: &[(&str, PlayerId, ZoneKind)]) -> Self {
        let cards: Vec<_> = specification
            .iter()
            .map(|(name, owner, zone)| crate::PuzzleCard {
                definition: pack.id_for_name(name).expect("card"),
                owner: *owner,
                zone: *zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        Self::with_cards(pack, cards)
    }
    pub(super) fn with_cards(pack: CardPack, cards: Vec<crate::PuzzleCard>) -> Self {
        let decks = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| {
                (
                    player,
                    cards
                        .iter()
                        .filter(|card| card.owner == player)
                        .map(|card| card.definition)
                        .collect(),
                )
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([179; 16]),
            [179; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("engine");
        Self {
            engine,
            decks,
            driver: Driver::new(),
        }
    }
    pub(super) fn cast(&mut self, name: &str) -> crate::PendingManaPaymentDecision {
        let definition = self.engine.pack.id_for_name(name).expect("definition");
        let object = self
            .engine
            .objects_in(self.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|object| self.engine.card_definition(*object) == Some(definition))
            .expect("hand card");
        let outcome = self.driver.submit(
            &mut self.engine,
            PlayerId(1),
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("payment: {outcome:?}")
        };
        payment
    }
    pub(super) fn elect_buyback(
        &mut self,
        payment: &crate::PendingManaPaymentDecision,
    ) -> crate::PendingManaPaymentDecision {
        let outcome = self.driver.submit(
            &mut self.engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Buyback,
            },
            String::new(),
        );
        let crate::MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("buyback election: {outcome:?}");
        };
        payment
    }
    pub(super) fn activate(&mut self, name: &str) -> crate::PendingManaPaymentDecision {
        let definition = self.engine.pack.id_for_name(name).expect("definition");
        let source = self
            .engine
            .objects_in(self.engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| self.engine.card_definition(*object) == Some(definition))
            .expect("ability source");
        let outcome = self.driver.submit(
            &mut self.engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("payment: {outcome:?}")
        };
        payment
    }
    pub(super) fn view(&self) -> PlayerView {
        self.view_with_projection().0
    }
    pub(super) fn view_with_projection(&self) -> (PlayerView, ViewerProjection) {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: self.engine.match_id().0,
                recipient: PlayerId(1),
                rules: self.engine.pack.ruleset().hash(),
                content: self.engine.pack.canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .expect("cursor");
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
        let view = self
            .engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("view");
        (view, projection)
    }
    pub(super) fn quote(&self, ids: &[u64]) -> Result<RecipientPaymentPrefix, SimulationError> {
        let view = self.view();
        prepare_recipient_payment_prefix(
            &self.engine.pack,
            &view
                .recipient()
                .search_request(&self.decks, &[], 1, [6; 32]),
            view.view(),
            ids,
            PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..PaymentPlanningLimits::default()
            },
        )
    }
    pub(super) fn plan(&self, ids: &[u64]) -> Result<RecipientPaymentReport, SimulationError> {
        let view = self.view();
        plan_recipient_payment_with_picks(
            &self.engine.pack,
            &view
                .recipient()
                .search_request(&self.decks, &[], 1, [6; 32]),
            view.view(),
            ids,
            PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..PaymentPlanningLimits::default()
            },
        )
    }
    pub(super) fn pay(
        &mut self,
        payment: &crate::PendingManaPaymentDecision,
        selection: crate::PaymentSelection,
    ) {
        self.driver.commit(
            &mut self.engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Pay(selection),
            },
        );
    }
}

#[path = "recipient_payment_prefix_cost_tests.rs"]
mod costs;

#[test]
fn selected_source_is_retained_in_one_pay_without_mutating_the_root() {
    discovery::generic_multimode_source_does_not_hide_payable_cast();
    discovery::back_face_payment_uses_whole_plan_without_a_prefix_preview();
    discovery::back_face_declines_when_only_the_front_face_cost_is_payable();
    discovery::additional_object_choices_still_complete_before_whole_payment();
    let mut fixture = Fixture::new(&["Grizzly Bears"], &["Forest", "Forest", "Black Lotus"]);
    fixture.cast("Grizzly Bears");
    let view = fixture.view();
    let payment = view.view().payment.as_ref().expect("payment");
    let forest = payment
        .sources
        .iter()
        .find(|offer| {
            view.view().battlefield.iter().any(|object| {
                Some(object.handle) == offer.source
                    && object.definition
                        == crate::VisiblePermanentDefinition::Card(
                            fixture.engine.pack.id_for_name("Forest").expect("forest"),
                        )
            })
        })
        .expect("source");
    let before = fixture.engine.serialization_record();
    let report = fixture.plan(&[forest.id]).expect("plan");
    let plan = report.plan.expect("complete");
    assert_eq!(plan.decision.steps.len(), 1);
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole Pay");
    };
    assert_eq!(
        selection.sources[0].source.0,
        forest.source.expect("bound source")
    );
    assert_eq!(
        selection.sources.len(),
        2,
        "selected forest plus one other mana source"
    );
    assert_eq!(fixture.engine.serialization_record(), before);
    assert!(fixture.plan(&[forest.id, forest.id]).is_err());
    assert!(fixture.plan(&[u64::MAX]).is_err());
}

#[test]
fn selected_floating_is_retained_and_completed_from_the_same_pool_unit() {
    let mut fixture = Fixture::new(&["Basalt Monolith"], &["Basalt Monolith"]);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    fixture.driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    fixture.cast("Basalt Monolith");
    let view = fixture.view();
    let floating = &view.view().payment.as_ref().expect("payment").floating;
    let before = fixture.engine.serialization_record();
    let plan = fixture
        .plan(&[floating[0].id])
        .expect("plan")
        .plan
        .expect("payment");
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole Pay");
    };
    assert_eq!(selection.floating, vec![floating[0].unit; 3]);
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn manual_forest_pick_and_undo_do_not_pay_or_mutate_the_host() {
    let mut fixture = Fixture::new(&["Llanowar Elves"], &["Forest"]);
    let payment = fixture.cast("Llanowar Elves");
    let view = fixture.view();
    let offer = &view.view().payment.as_ref().expect("payment").sources[0];
    let before = fixture.engine.serialization_record();
    let empty = fixture.quote(&[]).expect("empty");
    assert_eq!(empty.selected.payment_available.green, 0);
    assert_eq!(
        empty.selected.remaining[0].kind,
        crate::VisibleManaRequirementKind::Green
    );
    let selected = fixture.quote(&[offer.id]).expect("pick");
    assert_eq!(selected.selected.payment_available.green, 1);
    assert!(selected.selected.remaining.is_empty());
    assert!(selected.selected.after.permanents[0].tapped);
    assert!(
        selected.next[0].quote.is_err(),
        "ordinary source cannot repeat"
    );
    assert!(!fixture.quote(&[]).expect("undo").selected.after.permanents[0].tapped);
    assert!(fixture.quote(&[offer.id, offer.id]).is_err());
    assert!(fixture.quote(&[u64::MAX]).is_err());
    assert_eq!(fixture.engine.serialization_record(), before);
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources: payment.sources.clone(),
            ..Default::default()
        },
    );
    assert!(fixture.engine.project(PlayerId(1)).battlefield[0].tapped);
    assert_eq!(
        fixture.engine.project(PlayerId(1)).players[0].mana.green,
        0,
        "whole Pay spends the announced cost; the pick quote does not"
    );
}

#[test]
fn repeated_channel_picks_quote_life_cost_and_commit_the_same_costs() {
    super::recipient_phyrexian_payment_tests::every_color_life_payment_is_planned_and_committed_from_recipient_state();
    super::recipient_phyrexian_payment_tests::recipient_life_payment_keeps_the_generic_mana_source_binding();
    super::recipient_phyrexian_payment_tests::repeated_symbols_offer_full_life_and_exact_mixed_payment();
    let mut fixture = Fixture::new(&["Channel", "Basalt Monolith"], &["Forest", "Forest"]);
    let payment = fixture.cast("Channel");
    fixture.driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    fixture.driver.resolve(&mut fixture.engine);
    let payment = fixture.cast("Basalt Monolith");
    let view = fixture.view();
    let offer = view
        .view()
        .payment
        .as_ref()
        .expect("payment")
        .sources
        .iter()
        .find(|offer| offer.effect_handle.is_some())
        .expect("Channel");
    let before = fixture.engine.serialization_record();
    let first = fixture.quote(&[offer.id]).expect("first");
    assert_eq!(first.selected.after.players[0].life, 19);
    assert_eq!(first.selected.payment_available.colorless, 1);
    let second = first
        .next
        .iter()
        .find(|next| next.offer_id == offer.id)
        .expect("repeat")
        .quote
        .as_ref()
        .expect("quote");
    assert_eq!(second.after.players[0].life, 18);
    assert_eq!(second.payment_available.colorless, 2);
    let third = fixture
        .quote(&[offer.id, offer.id, offer.id])
        .expect("three");
    assert_eq!(third.selected.after.players[0].life, 17);
    assert!(third.selected.remaining.is_empty());
    let plan = fixture
        .plan(&[offer.id, offer.id])
        .expect("complete repeated effect picks")
        .plan
        .expect("payment");
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole Pay");
    };
    assert_eq!(
        selection.special_sources,
        vec![offer.effect_handle.unwrap(); 3]
    );
    assert_eq!(plan.life_after, 17);
    assert!(plan.opportunities.is_none());
    assert!(!plan.assumes_no_responses);
    assert_eq!(fixture.engine.serialization_record(), before);
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            special_sources: vec![payment.special_sources[0]; 3],
            ..Default::default()
        },
    );
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 17);
    assert_eq!(
        fixture.engine.project(PlayerId(1)).players[0]
            .mana
            .colorless,
        0
    );
}

#[test]
fn explicit_floating_offers_split_one_pool_unit_without_using_color_totals() {
    let mut fixture = Fixture::new(&["Basalt Monolith"], &["Basalt Monolith"]);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    fixture.driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let payment = fixture.cast("Basalt Monolith");
    let view = fixture.view();
    let offers = &view.view().payment.as_ref().expect("payment").floating;
    assert_eq!(offers.len(), 3);
    assert_eq!(offers[0].unit, offers[1].unit);
    let before = fixture.engine.serialization_record();
    let one = fixture.quote(&[offers[0].id]).expect("one");
    assert_eq!(one.selected.payment_available.colorless, 1);
    assert_eq!(one.selected.pool_kept.colorless, 2);
    assert_eq!(one.selected.remaining[0].amount, 2);
    let two = fixture.quote(&[offers[0].id, offers[1].id]).expect("two");
    assert_eq!(two.selected.payment_available.colorless, 2);
    assert_eq!(two.selected.pool_kept.colorless, 1);
    assert!(fixture.quote(&[offers[0].id, offers[0].id]).is_err());
    assert_eq!(fixture.engine.serialization_record(), before);
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            floating: offers.iter().map(|offer| offer.unit).collect(),
            ..Default::default()
        },
    );
    assert_eq!(
        fixture.engine.project(PlayerId(1)).players[0]
            .mana
            .colorless,
        0
    );
}

#[test]
fn a_mana_source_spends_only_the_explicit_floating_selected_for_its_own_cost() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}
{"oracle_id":"00000000-0000-4000-8000-000000000701","name":"Filter","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Add {G}{G}."}
{"oracle_id":"00000000-0000-4000-8000-000000000702","name":"Consumer","layout":"normal","mana_cost":"{3}","type_line":"Creature","power":"2","toughness":"2","oracle_text":""}"#).expect("pack");
    let mut fixture = Fixture::with_pack(pack, &["Consumer"], &["Forest", "Forest", "Filter"]);
    let first = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    fixture.driver.commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation: first },
    );
    let payment = fixture.cast("Consumer");
    let view = fixture.view();
    let pending = view.view().payment.as_ref().expect("payment");
    let filter_definition = fixture
        .engine
        .pack
        .id_for_name("Filter")
        .expect("definition");
    let filter_handle = view
        .view()
        .battlefield
        .iter()
        .find(|row| row.definition == crate::VisiblePermanentDefinition::Card(filter_definition))
        .expect("filter")
        .handle;
    let filter = pending
        .sources
        .iter()
        .find(|source| source.source == Some(filter_handle))
        .expect("filter offer");
    let forest = pending
        .sources
        .iter()
        .find(|source| source.source != Some(filter_handle))
        .expect("forest offer");
    let floating = pending.floating[0].id;
    let before = fixture.engine.serialization_record();
    assert!(
        fixture.quote(&[filter.id]).is_err(),
        "not selecting floating cannot spend it"
    );
    let picked = fixture
        .quote(&[floating, filter.id])
        .expect("filter with floating");
    assert_eq!(picked.selected.payment_available.green, 2);
    assert_eq!(picked.selected.pool_kept.green, 0);
    assert_eq!(picked.selected.remaining[0].amount, 1);
    let full = fixture
        .quote(&[floating, filter.id, forest.id])
        .expect("paid sources");
    assert_eq!(full.selected.payment_available.green, 3);
    assert!(full.selected.remaining.is_empty());
    assert_eq!(fixture.engine.serialization_record(), before);
    let mut sources = payment.sources.clone();
    // Choose one offered ability per physical source, then keep the filter
    // before the ordinary Forest: that activation needs the selected floating.
    let mut selected = std::collections::BTreeSet::new();
    sources.retain(|activation| selected.insert(activation.source));
    sources.sort_by_key(|activation| {
        fixture.engine.card_definition(activation.source) != Some(filter_definition)
    });
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources,
            floating: vec![pending.floating[0].unit],
            ..Default::default()
        },
    );
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].mana.green, 0);
}

#[path = "recipient_discovery_payment_tests.rs"]
mod discovery;
