//! A search that a rule stops, continued from recipient roots (rule 101.2).
use crate::common::{advance_quietly, issued, issued_payment};
use crate::damage_observation::{A, B, FOREST, check, position};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};

const ORB: &str = "5794b58e-f3b6-4637-b288-283b3a72a718";
const TUTOR: &str = "82004860-e589-4e38-8d61-8c0210e4ea39";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn count(game: &MagicEngine, kind: ZoneKind) -> usize {
    let context = game.state().active_flow_context().unwrap();
    let zone = context.location(kind, Some(A)).unwrap();
    context.objects_in(zone).unwrap().len()
}

#[test]
fn a_stopped_search_asks_nothing_in_either_root() {
    let mut cards = vec![(TUTOR, A, ZoneKind::Hand), (ORB, A, ZoneKind::Battlefield)];
    cards.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 2));
    cards.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    cards.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
    let mut game = position(include_str!("library_search_ban.jsonl"), &cards);
    let mut id = 1000;
    let object = object_in(&game, Some(A), ZoneKind::Hand, TUTOR);
    let command = MagicCommand::CastSpell { object };
    let outcome = issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command_id = game.pending_command_id().unwrap();
        issued_payment(&mut game, &payment, command_id);
        id = command_id.0 + 1;
    }
    check(&game, "the tutor on the stack");
    for viewer in [A, B] {
        let mut game = root(&game, viewer).expect("recipient root with the spell");
        let mut id = 2000;
        for _ in 0..12 {
            if count(&game, ZoneKind::Graveyard) == 1 {
                break;
            }
            let outcome = advance_quietly(&mut game, &mut id);
            assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
            assert!(game.pending_object_choice_decision().is_none());
            assert!(game.pending_object_group_decision().is_none());
        }
        assert_eq!(count(&game, ZoneKind::Graveyard), 1);
        assert_eq!(count(&game, ZoneKind::Library), 3);
        check(&game, "resolved");
    }
}
