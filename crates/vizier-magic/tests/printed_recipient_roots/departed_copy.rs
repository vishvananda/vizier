//! Recipient checks shared by printed scheduled-copy triggers.
use crate::common::{advance_quietly, pass, wire_pack};
use crate::knight::{resolve, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{EffectKind, PhaseKind, StepKind, TypedValue, ZoneKind};
use vizier_magic_wire::{
    MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectReference,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);

pub(crate) fn setup<'a>(
    source: &str,
    land: &'a str,
    mut rows: Vec<(&'a str, PlayerId, ZoneKind, u32)>,
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((land, player, ZoneKind::Library, 0), 5));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([103; 16]),
        [103; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

pub(crate) fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    game.state()
        .objects()
        .iter()
        .filter_map(|(id, object)| object.is_token().then_some(id))
        .collect()
}

pub(crate) fn advance_to_end(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..80 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player && turn.step == Some(StepKind::End) {
            return;
        }
        assert!(tokens(game).is_empty());
        let result = advance_quietly(game, id);
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("missing end step");
}

pub(crate) fn reject_forged_trigger(game: &MagicEngine, viewer: PlayerId) {
    assert!(
        root_with_graph(game, viewer, |graph| {
            let announcement = graph
                .stack
                .iter_mut()
                .find_map(|row| row.references.triggered.as_mut())
                .expect("trigger on stack");
            assert_eq!(announcement.captures.len(), 1);
            announcement.captures.clear();
        })
        .is_err()
    );
}

/// Start from the waiting effect. Reconstruct the end step before and
/// after resolving its trigger, using independent object identities.
pub(crate) fn check_wait(
    game: &MagicEngine,
    player: PlayerId,
    check: impl Fn(&MagicEngine, ObjectId),
) {
    assert!(tokens(game).is_empty());
    assert_eq!(game.audit_delayed_trigger_effects().count(), 1);
    for viewer in [A, B] {
        assert!(
            root_with_graph(game, viewer, |graph| {
                let live = graph.battlefield.first().unwrap().handle;
                let effect = graph
                    .effects
                    .iter_mut()
                    .find(|effect| matches!(effect.kind, EffectKind::DelayedTrigger(_)))
                    .unwrap();
                assert!(matches!(
                    effect.captured.as_slice(),
                    [TypedValue::Object(SemanticObjectReference::Snapshot(_))]
                ));
                effect.captured[0] = TypedValue::Object(SemanticObjectReference::Present(live));
            })
            .is_err()
        );
        assert!(
            root_with_graph(game, viewer, |graph| {
                let delayed = graph
                    .effects
                    .iter_mut()
                    .find_map(|effect| {
                        if let EffectKind::DelayedTrigger(trigger) = &mut effect.kind {
                            Some(trigger)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                delayed.event_kind = vizier_magic_wire::state::RuleTag(0);
            })
            .is_err()
        );
        let mut waiting = root(game, viewer).expect("waiting root");
        let mut id = 700;
        advance_to_end(&mut waiting, &mut id, player);
        assert!(tokens(&waiting).is_empty());
        assert_eq!(waiting.audit_delayed_trigger_effects().count(), 0);
        reject_forged_trigger(&waiting, viewer);
        let mut resolving = root(&waiting, viewer).expect("end step root");
        resolve(&mut resolving, &mut id);
        let after = root(&resolving, viewer).expect("copy on battlefield");
        let [token] = tokens(&after)[..] else {
            panic!("expected precisely one copy")
        };
        check(&after, token);
    }
}

pub(crate) fn check_name(game: &MagicEngine, token: ObjectId, expected: &str, player: PlayerId) {
    let current = game.current_characteristics(token).unwrap();
    assert_eq!(current.controller, Some(player));
    let catalog = game.card_pack().catalog();
    assert_eq!(
        catalog
            .registries
            .card_names
            .get(current.name)
            .unwrap()
            .external_id,
        expected
    );
}
