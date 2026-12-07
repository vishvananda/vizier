use super::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, MatchId, PlayerId, ZoneKind, meta,
    object_in, pass, submit,
};
use crate::AbilityActivation;

const SOURCE: &str = "00000000-0000-4000-8000-000000000352";
const FLYER: &str = "00000000-0000-4000-8000-000000000353";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000352","name":"Conditional Flier","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human Scout","oracle_text":"{0}: This creature gains flying until end of turn. Activate only if you control a creature with flying.","keywords":[],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000353","name":"Generic Bird","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bird","oracle_text":"Flying","keywords":["Flying"],"power":"1","toughness":"1"}"#;

pub(super) fn assert_controlled_flying_creature_activation_guard() {
    let pack = CardPack::from_json_lines(CARDS).expect("conditional flying pack");
    let source_definition = pack.id_for_oracle(SOURCE).expect("conditional source");
    let flyer_definition = pack.id_for_oracle(FLYER).expect("flying creature");
    let player = PlayerId(1);
    let opponent = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"flying-condition"),
        [17; 32],
        pack,
        [
            (player, vec![source_definition, flyer_definition]),
            (opponent, vec![source_definition, flyer_definition]),
        ],
        2,
    )
    .expect("engine");
    let mut command = 1;

    let source = object_in(&engine, Some(player), ZoneKind::Hand, SOURCE);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, opponent, &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);

    let activation = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    assert!(matches!(
        engine.submit(meta(&engine, player, command), activation),
        MagicOutcome::Rejected(super::CommandRejection::CannotPay)
    ));
    command += 1;

    let flyer = object_in(&engine, Some(player), ZoneKind::Hand, FLYER);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: flyer },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, opponent, &mut command);

    let outcome = engine.submit(
        meta(&engine, player, command),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    command += 1;
    pass(&mut engine, player, &mut command);
    pass(&mut engine, opponent, &mut command);
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .expect("flying keyword");
    assert!(
        engine
            .current_characteristics(source)
            .expect("source characteristics")
            .keywords
            .contains(&flying),
        "the activated ability grants flying to its source"
    );
}
