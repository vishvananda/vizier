//! Two independent ways to collect, then the activated ability's separate cost.
use crate::common::{advance_quietly, issued, issued_payment_with_picks, pass, region, submit};
use crate::evidence_payment::{
    A, B, BEAR, CRAB, SHOCK, ZERO, answer, committed, decisions, grave, pay_spell, reject, setup,
    wait,
};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::ObjectId;
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, SimulationError,
};

const SOURCE: &str = include_str!("izoni_center_of_the_web.jsonl");
const IZONI: &str = "8074afbf-190b-4a24-b939-cc559bdffe38";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn entry() -> (MagicEngine, u64) {
    let mut rows = vec![
        (IZONI, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Graveyard),
        (BEAR, A, ZoneKind::Graveyard),
        (CRAB, A, ZoneKind::Graveyard),
        (ZERO, A, ZoneKind::Graveyard),
        (SHOCK, A, ZoneKind::Graveyard),
        (CRAB, B, ZoneKind::Graveyard),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 5));
    let (mut game, mut id) = setup(SOURCE, rows);
    tap_mana(&mut game, &mut id, A, SWAMP, 1);
    tap_mana(&mut game, &mut id, A, FOREST, 5);
    let object = object_in(&game, Some(A), ZoneKind::Hand, IZONI);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    pay_spell(&mut game, &mut id, cast);
    for _ in 0..2 {
        committed(&pass(&mut game, &mut id));
    }
    object_in(&game, None, ZoneKind::Battlefield, IZONI);
    (game, id)
}

fn spiders(game: &MagicEngine, count: usize) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    let field = flow.location(ZoneKind::Battlefield, None).unwrap();
    let ids = flow
        .objects()
        .filter_map(|(id, row)| (row.location == field && row.is_token()).then_some(id))
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), count);
    let keywords = &game.card_pack().catalog().registries.keywords;
    for &id in &ids {
        let current = game.current_characteristics(id).unwrap();
        assert_eq!(current.controller, Some(A));
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            (2, 1)
        );
        for keyword in ["Reach", "Menace"] {
            let ability = keywords.id_for(keyword).unwrap();
            assert!(current.keywords.contains(&ability));
        }
    }
    ids
}

fn check_entry(game: &MagicEngine) {
    let bear = grave(game, BEAR);
    let shock = grave(game, SHOCK);
    reject(game, vec![bear, shock]);
    reject(game, vec![bear, bear]);
    reject(
        game,
        vec![object_in(game, Some(B), ZoneKind::Graveyard, CRAB)],
    );
    let mut declined = game.clone();
    answer(&mut declined, None);
    let mut paid = game.clone();
    answer(&mut paid, Some(vec![grave(game, CRAB)]));
    for viewer in [A, B] {
        let no = root(&declined, viewer).unwrap();
        spiders(&no, 0);
        grave(&no, CRAB);
        let yes = root(&paid, viewer).unwrap();
        spiders(&yes, 2);
        object_in(&yes, None, ZoneKind::Exile, CRAB);
        assert_eq!(region(&yes, A, ZoneKind::Graveyard).len(), 4);
        let mut attempt = yes;
        let command = activation(&attempt);
        let before = attempt.state().canonical_hash();
        assert!(matches!(
            submit(&mut attempt, &mut 1, A, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(before, attempt.state().canonical_hash());
    }
}

fn activation(game: &MagicEngine) -> MagicCommand {
    let definition = game.card_pack().id_for_oracle(IZONI).unwrap();
    let abilities = game.card_pack().activated_ability_definitions(definition);
    let [ability] = abilities.as_slice() else {
        panic!("one printed activation")
    };
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, IZONI),
            ability_ordinal: ability.ordinal,
        },
    }
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    // Cast on A's previous turn. Declare no attacks until A can attack again.
    let mut opponent_turn = false;
    for _ in 0..100 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        opponent_turn |= flow.turn.normal_turn_player == B;
        if opponent_turn
            && flow.turn.normal_turn_player == A
            && flow.turn.step == Some(StepKind::DeclareAttackers)
            && !matches!(flow.priority, PriorityState::Window { .. })
        {
            let izoni = object_in(game, None, ZoneKind::Battlefield, IZONI);
            let command = MagicCommand::DeclareAttackers {
                attacker_defenders: vec![],
                attackers: vec![izoni],
                defender: B,
                bands: vec![],
            };
            committed(&issued(game, id, A, &command));
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("next attack");
}

fn check_attack(game: &MagicEngine) {
    let cards = region(game, A, ZoneKind::Graveyard);
    assert_eq!(cards.len(), 4);
    let mut declined = game.clone();
    answer(&mut declined, None);
    spiders(&declined, 2);
    let mut paid = game.clone();
    answer(&mut paid, Some(cards));
    for viewer in [A, B] {
        let mut copy = root(&paid, viewer).unwrap();
        let tokens = spiders(&copy, 4);
        let mut id = 1;
        let command = activation(&copy);
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut id, A, &command)
        else {
            panic!("choose four tokens");
        };
        assert_eq!(payment.sacrifices.len(), 4);
        assert!(
            payment
                .sacrifices
                .iter()
                .all(|token| tokens.contains(token))
        );
        let picks = payment.sacrifices.clone();
        let command_id = copy.pending_command_id().unwrap();
        committed(&issued_payment_with_picks(
            &mut copy, &payment, command_id, &picks,
        ));
        spiders(&copy, 0);
        id = command_id.0 + 1;
        wait(&mut copy, &mut id);
        assert!(matches!(
            root(&copy, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        let mut payer = root(&copy, A).expect("private surveil continuation");
        let before = region(&payer, A, ZoneKind::Hand).len();
        let look = payer.pending_object_group_decision().unwrap();
        assert_eq!(look.candidates.len(), 2);
        let command = look.choose(vec![look.candidates[0]]).unwrap();
        let mut pending = payer.pending_command_id().unwrap().0;
        committed(&issued(&mut payer, &mut pending, A, &command));
        assert_eq!(region(&payer, A, ZoneKind::Graveyard).len(), 1);
        assert_eq!(region(&payer, A, ZoneKind::Hand).len(), before + 2);
        assert_eq!(payer.state().root_instance().players[&A].life.get(), 22);
        for seat in [A, B] {
            let after = root(&payer, seat).expect("resolved activation");
            spiders(&after, 0);
            assert_eq!(after.state().root_instance().players[&A].life.get(), 22);
        }
    }
}

#[test]
fn entry_and_attack_collect_independently_then_pay_four_tokens() {
    let (mut game, mut id) = entry();
    decisions(&game, check_entry);
    wait(&mut game, &mut id);
    let card = grave(&game, CRAB);
    id = answer(&mut game, Some(vec![card]));
    attack(&mut game, &mut id);
    decisions(&game, check_attack);
}
