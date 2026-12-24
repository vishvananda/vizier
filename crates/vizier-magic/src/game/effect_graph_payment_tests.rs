//! Ordinary private payment beside the existing typed effect producer fixtures.
use super::*;
use crate::game::test_support::{Driver, move_to_zone};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{DamageState, ManaKind, ObjectRole, PermanentState};
use crate::{
    PaymentOutcomeScope, PaymentPlanningLimits, PlayerView, RecipientHypothesisSource,
    RecipientPaymentFacts, RecipientPaymentRoot, SemanticHiddenRights, SemanticReferenceGraph,
    SemanticRootHypothesis, ViewerProjection, plan_recipient_payment_with_picks,
    prepare_recipient_interactions, prepare_recipient_payment_prefix,
};
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::Hash256;

const FOG: &str = "00000000-0000-4000-8000-000000009971";
const LOTUS: &str = "00000000-0000-4000-8000-000000009972";
const PAYMENT_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Payment Fog","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Prevent all combat damage that would be dealt this turn."}
{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Payment Lotus","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Add three mana of any one color."}"#;

pub(super) fn pack(source: &str) -> CardPack {
    CardPack::from_json_lines(&format!("{source}\n{PAYMENT_CARDS}")).unwrap()
}

pub(super) fn deck(pack: &CardPack, cards: Vec<CardDefId>) -> Vec<CardDefId> {
    [FOG, LOTUS]
        .into_iter()
        .map(|oracle| pack.id_for_oracle(oracle).unwrap())
        .chain(cards)
        .collect()
}

pub(super) fn assert_payment(engine: &MagicEngine) {
    let mut engine = engine.clone();
    let fog = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, FOG);
    let lotus = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, LOTUS);
    move_to_zone(
        &mut engine,
        fog,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        10_000,
    );
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        lotus,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(1),
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        10_001,
    );
    let mut driver = Driver::new();
    driver.next_command = 10_002;
    let activation = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let fog = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FOG);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: fog },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("Fog payment: {outcome:?}")
    };
    let current = view(&engine);
    let before = engine.serialization_record();
    let request = current
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..Default::default()
    };
    let prepared =
        prepare_recipient_interactions(engine.card_pack(), &request, current.view(), limits)
            .expect("ordinary payment beside typed effect producer");
    assert!(prepared.payments.iter().any(|offer| {
        offer
            .report
            .as_ref()
            .is_ok_and(|report| report.plan.is_some())
    }));
    let picks = vec![current.view().payment.as_ref().unwrap().floating[0].id];
    let prefix = prepare_recipient_payment_prefix(
        engine.card_pack(),
        &request,
        current.view(),
        &picks,
        limits,
    )
    .expect("selected Lotus mana beside effects");
    assert!(prefix.selected.remaining.is_empty());
    let whole = plan_recipient_payment_with_picks(
        engine.card_pack(),
        &request,
        current.view(),
        &picks,
        limits,
    )
    .expect("whole payment")
    .plan
    .expect("payable");
    assert_eq!(engine.serialization_record(), before);
    let facts = RecipientPaymentFacts::from_view(
        engine.card_pack(),
        request.graph,
        current.recipient().knowledge(),
        current.recipient().rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        engine.card_pack().clone(),
        request.graph,
        &facts,
    )
    .unwrap();
    assert_eq!(root.state.effects().len(), engine.state.effects().len());
    for row in &request.graph.battlefield {
        assert_eq!(
            root.current_characteristics(bindings[&row.handle]).unwrap(),
            row.characteristics
        );
    }
    let effects_before = engine
        .state
        .effects()
        .iter()
        .map(|(id, effect)| (id, effect.clone()))
        .collect::<Vec<_>>();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life.get(),
        whole.life_after
    );
    assert_eq!(
        engine
            .state
            .effects()
            .iter()
            .map(|(id, effect)| (id, effect.clone()))
            .collect::<Vec<_>>(),
        effects_before
    );
}

fn view(engine: &MagicEngine) -> PlayerView {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(1),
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
    engine
        .player_view(
            &mut ViewerProjection::for_player_view(PlayerId(1), 9),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap()
}

struct CostFactsOnly;
impl RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &SemanticReferenceGraph,
        _: &crate::recipient::knowledge_batch::RecipientKnowledge,
        _: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<SemanticRootHypothesis, SimulationError> {
        Err(SimulationError::UnsupportedProfile)
    }
    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &crate::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<RecipientPaymentRoot, SimulationError> {
        RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(RecipientPaymentRoot::Facts)
    }
}
