use super::*;
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest, ZoneKind,
};
use crate::{AnalysisHandle, CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId};

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    MagicEngine::new_with_opening_hands(
        MatchId([72; 16]),
        [72; 32],
        pack,
        [(PlayerId(1), vec![land; 3]), (PlayerId(2), vec![land; 3])],
        2,
    )
    .unwrap()
}

fn hand(context: &Context) -> Vec<AnalysisHandle> {
    context
        .view
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(context.view.viewer))
        .flat_map(|zone| &zone.cards)
        .map(|card| context.handle(card.handle).unwrap())
        .collect()
}

fn commit(engine: &mut MagicEngine, event: MagicEventKind) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(104)), vec![event]),
        MagicOutcome::Committed(_)
    ));
}

fn hide(engine: &mut MagicEngine, object: ObjectId) {
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Library, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).unwrap();
    commit(engine, MagicEventKind::ZoneChanged(batch));
}

#[test]
fn semantic_bindings_never_reuse_a_departed_highest_handle() {
    let mut engine = engine();
    let (first, mut next) = Context::semantic_seed(&engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let old = *hand(&first).iter().max().unwrap();
    let object = first.object(old).unwrap();
    hide(&mut engine, object);
    let hidden = first.refreshed(&engine, &mut next).unwrap();
    assert!(hidden.object(old).is_err());
    let event = crate::game::draw::next_card_event(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    commit(&mut engine, event);
    let returned = hidden.refreshed(&engine, &mut next).unwrap();
    assert!(returned.object(old).is_err());
    let new = *hand(&returned).iter().max().unwrap();
    assert!(new.0 > old.0);
    assert_ne!(returned.object(new).unwrap(), object);
    assert_eq!(
        first.object(old).unwrap(),
        object,
        "parent projection remains immutable"
    );
}

#[test]
fn semantic_bindings_do_not_seed_hidden_root_identity_or_reuse_shuffle_handles() {
    let mut engine = engine();
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    let roots = BTreeMap::from([(AnalysisHandle(u64::MAX), library)]);
    let (context, mut next) = Context::semantic_seed(&engine, &roots, PlayerId(1)).unwrap();
    let (_, ordinary_next) =
        Context::semantic_seed(&engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    assert_eq!(
        next, ordinary_next,
        "invisible root labels cannot influence allocation"
    );
    assert!(context.object(AnalysisHandle(u64::MAX)).is_err());
    let old_hand = hand(&context);
    let event = crate::game::shuffle::library_event(&engine.state, PlayerId(1)).unwrap();
    commit(&mut engine, event);
    let refreshed = context.refreshed(&engine, &mut next).unwrap();
    for old in old_hand {
        assert!(refreshed.object(old).is_err());
    }
    assert!(
        hand(&refreshed)
            .iter()
            .all(|handle| handle.0 > ordinary_next)
    );
}

#[test]
fn semantic_position_refreshes_every_recipient_through_real_commands() {
    let engine = engine();
    let position = HypotheticalPosition::new(engine, 72, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let old = hand(position.context(PlayerId(1)).unwrap())[0];
    let action = SimulationAction {
        player: PlayerId(1),
        kind: super::super::SimulationActionKind::PlayLand(old),
    };
    let SemanticTransition::Complete {
        position: child,
        work_used,
        ..
    } = position.fork_after(&action, 4096).unwrap()
    else {
        panic!("work limit")
    };
    assert!(work_used > 0);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert!(position.observe(viewer).unwrap().battlefield.is_empty());
        assert_eq!(child.observe(viewer).unwrap().battlefield.len(), 1);
    }
    assert!(child.context(PlayerId(1)).unwrap().object(old).is_err());
    assert!(child.fork_after(&action, 4096).is_err());
    assert!(position.observe(PlayerId(99)).is_err());
    assert!(matches!(
        position.fork_after(&action, 0).unwrap(),
        SemanticTransition::WorkLimit { work_used: 0 }
    ));
    assert_eq!(hand(position.context(PlayerId(1)).unwrap()).len(), 2);
}

#[test]
fn semantic_object_answers_execute_real_mulligan_bottom_choices() {
    use crate::{ObjectGroupChoiceKind, SemanticDecisionKind, SimulationActionKind};
    let base = engine();
    let land = base
        .card_definition(base.objects_in(base.location(ZoneKind::Library, Some(PlayerId(1))))[0])
        .unwrap();
    let engine = MagicEngine::new_complete_match(
        MatchId([73; 16]),
        [73; 32],
        base.pack.clone(),
        [(PlayerId(1), vec![land; 9]), (PlayerId(2), vec![land; 9])],
        3,
    )
    .unwrap();
    let mut position = HypotheticalPosition::new(engine, 73, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    for (player, kind) in [
        (PlayerId(1), SimulationActionKind::Mulligan),
        (PlayerId(2), SimulationActionKind::Keep),
    ] {
        let SemanticTransition::Complete { position: next, .. } = position
            .fork_after(&SimulationAction { player, kind }, 4096)
            .unwrap()
        else {
            panic!("work limit")
        };
        position = *next;
    }
    let request = position
        .observe(PlayerId(1))
        .unwrap()
        .object_group
        .as_ref()
        .unwrap();
    assert_eq!(request.kind, ObjectGroupChoiceKind::OpeningHandBottom);
    let answers = position.pending_answers(1024).unwrap();
    assert!(answers.complete);
    assert_eq!(answers.choices.len(), 3);
    assert!(!position.pending_answers(1).unwrap().complete);
    for answer in &answers.choices {
        let SemanticTransition::Complete {
            position: child, ..
        } = position.fork_after_answer(answer, 4096).unwrap()
        else {
            panic!("work limit")
        };
        assert_eq!(hand(child.context(PlayerId(1)).unwrap()).len(), 2);
        assert!(child.observe(PlayerId(1)).unwrap().object_group.is_none());
    }
    let invalid = SemanticDecisionAnswer {
        player: PlayerId(1),
        kind: SemanticDecisionKind::Objects {
            kind: ObjectGroupChoiceKind::CostPayment,
            objects: Vec::new(),
        },
    };
    assert!(position.fork_after_answer(&invalid, 4096).is_err());
    let invalid = SemanticDecisionAnswer {
        player: PlayerId(1),
        kind: SemanticDecisionKind::Objects {
            kind: request.kind,
            objects: vec![AnalysisHandle(u64::MAX)],
        },
    };
    assert!(position.fork_after_answer(&invalid, 4096).is_err());
    let invalid = SemanticDecisionAnswer {
        player: PlayerId(1),
        kind: SemanticDecisionKind::CancelObjects(request.kind),
    };
    assert!(position.fork_after_answer(&invalid, 4096).is_err());
    assert_eq!(hand(position.context(PlayerId(1)).unwrap()).len(), 3);
}

/// Pays the payment `position` asks for whole, with the shortest prefix of
/// its offered sources that pays it: what a payer paying source by source
/// until the cost is met would name.
pub(super) fn pay_whole(position: &SemanticPosition) -> SemanticPosition {
    let sources = position
        .legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .filter_map(|action| match action.kind {
            crate::SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
                ..
            } => Some(crate::SimulationManaActivation {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    for count in 0..=sources.len() {
        let answer = SemanticDecisionAnswer {
            player: position.actor(),
            kind: crate::SemanticDecisionKind::Payment(crate::SemanticPaymentAnswer::Pay(
                crate::SimulationPaymentSelection {
                    sources: sources[..count].to_vec(),
                    ..crate::SimulationPaymentSelection::default()
                },
            )),
        };
        if let Ok(SemanticTransition::Complete { position, .. }) =
            position.fork_after_answer(&answer, 4096)
        {
            return *position;
        }
    }
    panic!("no prefix of the offered sources pays")
}

#[path = "semantic_position_object_tests.rs"]
mod objects;

#[path = "semantic_position_payment_tests.rs"]
mod payment;

#[path = "semantic_position_scalar_tests.rs"]
mod scalars;

#[path = "semantic_position_mana_tests.rs"]
mod mana;

#[path = "semantic_position_reference_tests.rs"]
mod references;

#[path = "semantic_position_cost_tests.rs"]
mod costs;

#[path = "semantic_position_cost_source_tests.rs"]
mod cost_sources;

#[path = "semantic_position_activation_tests.rs"]
mod activations;

#[path = "semantic_position_activation_capture_tests.rs"]
mod activation_captures;

#[path = "semantic_position_trigger_tests.rs"]
mod triggers;

#[path = "semantic_position_trigger_payload_tests.rs"]
mod trigger_payload;

#[path = "semantic_position_pending_trigger_tests.rs"]
mod pending_trigger;

#[path = "semantic_position_snapshot_characteristics_tests.rs"]
mod snapshot_characteristics;

#[path = "semantic_position_history_tests.rs"]
mod history;

#[path = "semantic_position_relation_tests.rs"]
mod relations;

#[path = "semantic_position_counter_tests.rs"]
mod counters;

#[path = "semantic_position_duration_tests.rs"]
mod durations;

#[path = "semantic_position_designation_tests.rs"]
mod designations;

#[path = "semantic_position_representation_tests.rs"]
mod representation;

#[path = "semantic_position_location_tests.rs"]
mod locations;

#[path = "semantic_position_incarnation_tests.rs"]
mod incarnations;

#[path = "semantic_position_battlefield_tests.rs"]
mod battlefield;
