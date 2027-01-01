//! Printed loyalty abilities through the normal stack and recipient decisions.
use crate::common::{issued, region};
use crate::exile_copy_offer::{
    A, B, answer, bolt, choose_original, committed, count, fixture, life, main_phase, offer, roots,
};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{AbilityActivation, MagicCommand, MagicEngine, Target, TargetSelection};

const CARD: &str = "68e12748-9a7b-4e99-a6de-be097a269342";
const SOURCE: &str = include_str!("chandra_pyromaster.jsonl");

fn activate(game: &MagicEngine, ability_ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, CARD),
            ability_ordinal,
        },
    }
}

#[test]
fn printed_exile_selects_one_and_casts_separate_copies() {
    let (mut game, mut id) = fixture(SOURCE, CARD, 4, &[]);
    resolve(&mut game, &mut id);
    roots(&game);
    // Earn the counters over four turns. Keep the source at one loyalty.
    for _ in 0..4 {
        let command = activate(&game, 0);
        let outcome = issued(&mut game, &mut id, A, &command);
        let pending = game
            .pending_target_decision()
            .unwrap_or_else(|| panic!("{outcome:?}"));
        assert_eq!(pending.groups.len(), 2);
        let command = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: vec![
                TargetSelection {
                    group_id: pending.groups[0].id,
                    targets: vec![Target::Player(B)],
                    divisions: vec![],
                },
                TargetSelection {
                    group_id: pending.groups[1].id,
                    targets: vec![],
                    divisions: vec![],
                },
            ],
        };
        committed(&answer(&mut game, &mut id, &command));
        resolve(&mut game, &mut id);
        resolve(&mut game, &mut id);
        main_phase(&mut game, &mut id);
    }
    assert_eq!(life(&game, B), 16);
    let mut game = root(&game, B).expect("observer priority root");
    id = 500;
    let command = activate(&game, 2);
    committed(&issued(&mut game, &mut id, A, &command));
    roots(&game);
    choose_original(&mut game, &mut id, 10);
    // One older card, ten arrivals, three copies of the selected card.
    assert_eq!(count(&game, ZoneKind::Exile), 14);
    bolt(&mut game, &mut id, 3, B);
    let mut partial = game.clone();
    let mut alternate = id;
    committed(&offer(&mut partial, &mut alternate, 2, false));
    assert_eq!(count(&partial, ZoneKind::Exile), 11);
    assert_eq!(count(&partial, ZoneKind::Stack), 1);
    roots(&partial);
    resolve(&mut partial, &mut alternate);
    assert_eq!(life(&partial, B), 13);
    bolt(&mut game, &mut id, 2, A);
    bolt(&mut game, &mut id, 1, B);
    assert_eq!(count(&game, ZoneKind::Exile), 11);
    assert_eq!(count(&game, ZoneKind::Stack), 3);
    roots(&game);
    for (controller, opponent) in [(20, 13), (17, 13), (17, 10)] {
        resolve(&mut game, &mut id);
        assert_eq!((life(&game, A), life(&game, B)), (controller, opponent));
        assert!(region(&game, A, ZoneKind::Graveyard).is_empty());
        roots(&game);
    }
}
