//! Public creation receipts and resolution from each recipient's own objects.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    EffectKind, ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

pub(super) fn setup(
    source: &str,
    hand: &str,
    lands: usize,
    permanents: &[(&str, u32)],
) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let card = |oracle: &str, owner, zone, counters| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: counters,
        attached_to: None,
    };
    let mut cards = vec![card(hand, A, ZoneKind::Hand, 0)];
    cards.extend(
        permanents
            .iter()
            .map(|&(oracle, counters)| card(oracle, A, ZoneKind::Battlefield, counters)),
    );
    cards.extend(std::iter::repeat_n(
        card(MOUNTAIN, A, ZoneKind::Battlefield, 0),
        lands,
    ));
    for owner in [A, B] {
        cards.extend(std::iter::repeat_n(
            card(MOUNTAIN, owner, ZoneKind::Library, 0),
            4,
        ));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20; 2],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, None);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, hand);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(&mut game, payment, pending));
        id = pending.0 + 1;
    } else {
        committed(&outcome);
    }
    (game, id)
}

pub(super) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(super) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        committed(&pass(game, id));
    }
}

pub(super) fn advance(
    game: &mut MagicEngine,
    id: &mut u64,
    phase: PhaseKind,
    step: Option<StepKind>,
) {
    for _ in 0..24 {
        let flow = game.state().active_flow_context().unwrap().flow();
        let declaration = matches!(
            step,
            Some(StepKind::DeclareAttackers | StepKind::DeclareBlockers)
        );
        if flow.turn.phase == phase
            && flow.turn.step == step
            && (!declaration || !matches!(flow.priority, PriorityState::Window { .. }))
        {
            return;
        }
        committed(&pass(game, id));
    }
    panic!("missed {phase:?} {step:?}");
}

pub(super) fn power(game: &MagicEngine, object: ObjectId) -> i64 {
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

pub(super) fn tokens(game: &MagicEngine) -> (usize, Vec<ObjectId>) {
    let mut originals = 0;
    let mut copies = Vec::new();
    for (object, row) in game.state().active_objects() {
        if row.is_token()
            && let ObjectRole::Permanent(permanent) = &row.role
        {
            if row.representation.card_like().unwrap().copy.is_some() {
                assert!(permanent.tapped);
                copies.push(object);
            } else {
                assert!(!permanent.tapped);
                originals += 1;
            }
        }
    }
    (originals, copies)
}

pub(super) fn attack(game: &mut MagicEngine, id: &mut u64, printed: &[&str]) {
    advance(
        game,
        id,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let attackers = printed
        .iter()
        .map(|oracle| object_in(game, None, ZoneKind::Battlefield, oracle))
        .collect();
    let command = MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers,
        defender: B,
        bands: Vec::new(),
    };
    committed(&issued(game, id, A, &command));
    for viewer in [A, B] {
        root(game, viewer).expect("trigger before the copy set is selected");
    }
    resolve(game, id);
}

pub(super) fn check_receipt(game: &MagicEngine, originals: usize, powers: &[i64]) {
    let (preserved, copies) = tokens(game);
    assert_eq!(preserved, originals);
    let mut actual: Vec<_> = copies.iter().map(|object| power(game, *object)).collect();
    actual.sort_unstable();
    assert_eq!(actual, powers);
    let flow = game.state().active_flow_context().unwrap().flow();
    let combat = flow.combat.as_ref().unwrap();
    for object in copies {
        let entry = combat
            .attackers
            .iter()
            .find(|entry| entry.attacker == object)
            .unwrap();
        assert_eq!(entry.defending_player, B);
        assert_eq!(
            entry.origin,
            vizier_magic_wire::state::AttackOrigin::PutAttacking
        );
    }
    let mut delayed = game.audit_delayed_trigger_effects();
    assert_eq!(delayed.next().unwrap().captured.len(), powers.len());
    assert!(delayed.next().is_none());
}

pub(super) fn reject_duplicates(game: &MagicEngine, viewer: PlayerId) {
    let altered = root_with_graph(game, viewer, |graph| {
        let receipt = graph
            .effects
            .iter_mut()
            .find(|effect| {
                matches!(effect.kind, EffectKind::DelayedTrigger(_)) && effect.captured.len() == 2
            })
            .unwrap();
        receipt.captured[1] = receipt.captured[0].clone();
    });
    assert!(altered.is_err());
    // In the token case substitute a real original token, also controlled
    // by A. For the modified creatures, substitute a printed permanent.
    let foreign = root_with_graph(game, viewer, |graph| {
        use vizier_magic_wire::{SemanticObjectReference, state::TypedValue};
        let original = graph
            .battlefield
            .iter()
            .filter(|row| {
                row.representation
                    .known()
                    .is_some_and(|card| card.copy.is_none())
            })
            .max_by_key(|row| row.representation.is_token())
            .unwrap();
        let receipt = graph
            .effects
            .iter_mut()
            .find(|effect| {
                matches!(effect.kind, EffectKind::DelayedTrigger(_)) && effect.captured.len() == 2
            })
            .unwrap();
        receipt.captured[0] = TypedValue::Object(SemanticObjectReference::Present(original.handle));
    });
    assert!(foreign.is_err());
}

pub(super) fn unblocked(game: &mut MagicEngine, id: &mut u64, life: i64) {
    advance(game, id, PhaseKind::Combat, Some(StepKind::DeclareBlockers));
    let command = MagicCommand::DeclareBlockers { blocks: Vec::new() };
    committed(&issued(game, id, B, &command));
    advance(game, id, PhaseKind::Combat, Some(StepKind::EndOfCombat));
    assert_eq!(
        game.state()
            .active_instance()
            .players
            .get(&B)
            .unwrap()
            .life
            .get(),
        life
    );
}

pub(super) fn resolve_delay(game: &MagicEngine, originals: usize) {
    assert_eq!(tokens(game).1.len(), 2);
    assert!(game.audit_delayed_trigger_effects().next().is_none());
    for viewer in [A, B] {
        let altered = root_with_graph(game, viewer, |graph| {
            let captures = &mut graph.stack[0]
                .references
                .triggered
                .as_mut()
                .unwrap()
                .captures;
            assert_eq!(captures.len(), 2);
            captures[1] = captures[0].clone();
        });
        assert!(altered.is_err());
        let mut copy = root(game, viewer).unwrap();
        let mut id = 5000;
        resolve(&mut copy, &mut id);
        assert_eq!(tokens(&copy), (originals, Vec::new()));
        for seat in [A, B] {
            let settled = root(&copy, seat).unwrap();
            assert_eq!(tokens(&settled), (originals, Vec::new()));
        }
    }
}
