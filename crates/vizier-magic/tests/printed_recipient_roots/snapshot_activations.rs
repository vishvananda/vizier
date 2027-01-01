//! Shared checks for the two rules that read a donor at resolution.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{Color, EffectKind, EffectKindId, PhaseKind, TypedValue, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(crate) fn setup(source: &str, cards: &[(&str, PlayerId, ZoneKind)]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let cards = cards
        .iter()
        .copied()
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|player| std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4)),
        )
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..12 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            for viewer in [A, B] {
                root(&game, viewer).expect("initial root");
            }
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
    panic!("expected the first main phase")
}

pub(crate) fn battlefield(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

pub(crate) fn granted(game: &MagicEngine, oracle: &str) -> Option<u32> {
    let holder = battlefield(game, oracle);
    game.effective_granted_activation_ordinal(holder, holder, 1)
}

pub(crate) fn activation(source: ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}

pub(crate) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(crate) fn pay(game: &mut MagicEngine, id: &mut u64, outcome: &MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(game, payment, pending));
        *id = pending.0 + 1;
    } else {
        committed(outcome);
    }
}

pub(crate) fn select(game: &mut MagicEngine, id: &mut u64, donor: &str, excluded: &str) {
    let pending = game.pending_target_decision().expect("donor selection");
    assert_eq!(pending.authority, A);
    assert!(
        pending
            .choose_single(Target::Object(battlefield(game, excluded)))
            .is_none()
    );
    let choose = pending
        .choose_single(Target::Object(battlefield(game, donor)))
        .unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &choose);
    pay(game, id, &outcome);
    resolve(game, id);
}

pub(crate) fn power(game: &MagicEngine, oracle: &str) -> i64 {
    game.current_characteristics(battlefield(game, oracle))
        .unwrap()
        .power
        .unwrap()
        .get()
}

/// Exercise the payment and stack continuation on fresh roots. The entire
/// price is paid using Islands despite the red mana symbol.
pub(crate) fn pump(game: &mut MagicEngine, id: &mut u64, holder: &str, result: i64) {
    let command = activation(battlefield(game, holder), granted(game, holder).unwrap());
    let outcome = issued(game, id, A, &command);
    pay(game, id, &outcome);
    for viewer in [A, B] {
        let mut stack = root(game, viewer).expect("borrowed ability on the stack");
        let mut next = 5000;
        resolve(&mut stack, &mut next);
        assert_eq!(power(&stack, holder), result);
    }
    resolve(game, id);
    assert_eq!(power(game, holder), result);
    for viewer in [A, B] {
        let restored = root(game, viewer).expect("resolved activation");
        assert_eq!(power(&restored, holder), result);
    }
}

/// Changing only the operation and making the operand shape agree still
/// cannot turn one grant into the other. Its program fixes the scope.
pub(crate) fn reject_swapped_permission(game: &MagicEngine, has_permission: bool) {
    for viewer in [A, B] {
        let result = root_with_graph(game, viewer, |graph| {
            let mut altered = false;
            for effect in &mut graph.effects {
                let EffectKind::Continuous(continuous) = &mut effect.kind else {
                    continue;
                };
                let [part] = continuous.parts.as_mut_slice() else {
                    continue;
                };
                let expected = if has_permission { 59 } else { 60 };
                if part.operation != EffectKindId(expected) {
                    continue;
                }
                if has_permission {
                    assert_eq!(effect.captured.pop(), Some(TypedValue::Color(Color::Blue)));
                    part.operation = EffectKindId(60);
                    part.capture_range.end -= 1;
                } else {
                    effect.captured.push(TypedValue::Color(Color::Blue));
                    part.operation = EffectKindId(59);
                    part.capture_range.end += 1;
                }
                altered = true;
                break;
            }
            assert!(altered);
        });
        assert!(result.is_err());
    }
}
