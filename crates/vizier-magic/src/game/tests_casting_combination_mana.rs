//! Casting a spell whose resolution divides mana between two colors.
//!
//! The spell's additional cost sacrifices a creature, the division is bounded
//! by that creature's last known mana value, and the controller chooses how
//! much of the first color to take while the rest arrives in the second.

use super::*;

const COMBINATION_RITUAL: &str = "00000000-0000-4000-8000-000000000104";
const COMBINATION_FODDER: &str = "00000000-0000-4000-8000-000000000105";
const COMBINATION_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000104","name":"Typed Combination Ritual","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana in any combination of {B} and/or {R}, where X is the sacrificed creature's mana value."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000105","name":"Typed Combination Fodder","layout":"normal","mana_cost":"{3}","type_line":"Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
);

pub(in crate::game) fn a_combination_mana_spell_divides_the_sacrificed_mana_value_between_its_colors()
 {
    let pack = CardPack::from_json_lines(COMBINATION_CARDS).expect("combination pack");
    let spell_definition = pack
        .id_for_oracle(COMBINATION_RITUAL)
        .expect("combination ritual");
    let fodder_definition = pack.id_for_oracle(COMBINATION_FODDER).expect("fodder");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"combination-mana"),
        [21; 32],
        pack,
        [
            (p1, vec![spell_definition, fodder_definition]),
            (p2, vec![fodder_definition; 2]),
        ],
        2,
    )
    .expect("game");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&p1)
        .expect("player")
        .unlimited_mana = true;

    let fodder = object_in(&engine, Some(p1), ZoneKind::Hand, COMBINATION_FODDER);
    committed(&engine.submit(
        meta(&engine, p1, 1),
        MagicCommand::CastSpell { object: fodder },
    ));
    committed(&engine.submit(meta(&engine, p1, 2), MagicCommand::PassPriority));
    committed(&engine.submit(meta(&engine, p2, 3), MagicCommand::PassPriority));
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, COMBINATION_FODDER);
    let spell = object_in(&engine, Some(p1), ZoneKind::Hand, COMBINATION_RITUAL);
    let outcome = engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("additional sacrifice payment: {outcome:?}")
    };
    committed(&engine.submit(
        meta(&engine, p1, 4),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    ));
    committed(&engine.submit(meta(&engine, p1, 5), MagicCommand::PassPriority));
    let MagicOutcome::SuspendedVariables(choice) =
        engine.submit(meta(&engine, p2, 6), MagicCommand::PassPriority)
    else {
        panic!("combination mana split choice")
    };
    assert_eq!(choice.variables.len(), 1);
    assert_eq!(choice.variables[0].minimum.get(), 0);
    assert_eq!(choice.variables[0].maximum.get(), 3);
    let command = choice
        .choose(crate::state::VariableId(1), 1_i64.into())
        .expect("black mana amount");
    committed(&engine.submit(
        meta(
            &engine,
            choice.player,
            engine.pending_command_id().unwrap().0,
        ),
        command,
    ));

    let mana = &engine.player(p1).expect("player").mana;
    assert_eq!(
        mana.iter()
            .find(|unit| unit.kind == ManaKind::Black)
            .map(|unit| unit.amount.get()),
        Some(1)
    );
    assert_eq!(
        mana.iter()
            .find(|unit| unit.kind == ManaKind::Red)
            .map(|unit| unit.amount.get()),
        Some(2)
    );
    assert_ne!(
        object_in(&engine, Some(p1), ZoneKind::Graveyard, COMBINATION_FODDER),
        spell
    );
}
