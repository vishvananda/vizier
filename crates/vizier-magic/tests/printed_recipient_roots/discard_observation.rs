//! A discard ordered by the active player, with a choice made by the opponent.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::object_in;
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
const SPELL: &str = "a21c85f3-482b-47e5-9321-0ca21e110bd8";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

pub(super) fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "discard", stage);
    }
}

/// Stop with the trigger on the stack. All answers are bound through issued
/// recipient actions, including the choice from a hand hidden from the caster.
pub(super) fn discard(source: &str, discarded: &str, permanents: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (discarded, B, ZoneKind::Hand),
    ];
    rows.extend(permanents.iter().map(|id| (*id, B, ZoneKind::Battlefield)));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 3));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([87; 16]),
        [87; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20, 20],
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
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    both(&game, "before casting");
    let object = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    let cast = MagicCommand::CastSpell { object };
    let MagicOutcome::Suspended(targets) = issued(&mut game, &mut id, A, &cast) else {
        panic!("expected target player");
    };
    id = game.pending_command_id().unwrap().0;
    let target = targets.choose_single(Target::Player(B)).unwrap();
    let outcome = issued(&mut game, &mut id, A, &target);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        let paid = issued_payment(&mut game, &payment, command);
        assert!(matches!(paid, MagicOutcome::Committed(_)));
        id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    both(&game, "before resolving");
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    let choice = game
        .pending_object_choice_decision()
        .unwrap_or_else(|| panic!("expected discard, got {outcome:?}"));
    assert_eq!(choice.authority, B);
    both(&game, "opponent chooses a discard");
    let object = object_in(&game, Some(B), ZoneKind::Hand, discarded);
    id = game.pending_command_id().unwrap().0;
    let answer = choice.choose(object).unwrap();
    let outcome = issued(&mut game, &mut id, B, &answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    both(&game, "trigger on stack");
    (game, id)
}
