use super::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, MatchId, PlayerId, ZoneKind, committed,
    meta, object_in, pass, submit,
};
use crate::state::VariableId;

const BATTERY: &str = "00000000-0000-4000-8000-000000000335";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000335","name":"Variable Mana Battery","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters with two charge counters on it.\n{T}, Remove any number of charge counters from this artifact: Add {B}, then add an additional {B} for each charge counter removed this way.","keywords":[],"produced_mana":null}"#;

pub(super) fn assert_variable_source_counter_mana_pays_the_selected_count_before_producing_mana() {
    let pack = CardPack::from_json_lines(CARDS).expect("battery pack");
    let definition = pack.id_for_oracle(BATTERY).expect("battery");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"variable-battery"),
        [37; 32],
        pack,
        [(player, vec![definition]), (PlayerId(2), vec![definition])],
        1,
    )
    .expect("battery game");
    let mut command = 1;
    let card = object_in(&engine, Some(player), ZoneKind::Hand, BATTERY);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: card },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, BATTERY);
    let activated = engine
        .effective_activated_abilities(source)
        .expect("activated abilities");
    let [(_, activated_definition)] = activated.as_slice() else {
        panic!("variable battery activated abilities: {}", activated.len());
    };
    assert_eq!(
        activated_definition.activation_time_source_counter_payment(),
        Some((vizier_content_magic::CounterKind::Charge, 0))
    );
    let ability_ordinal = activated[0].0;
    let definition = engine
        .effective_mana_ability_definition(source, ability_ordinal)
        .expect("battery mana definition");
    assert_eq!(
        definition.activation_time_source_counter_payment(),
        Some((vizier_content_magic::CounterKind::Charge, 0))
    );
    assert!(crate::game::mana_ability_needs_activation(
        engine.pack.catalog(),
        definition
    ));
    let outcome = engine.submit(
        meta(&engine, player, command),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source,
                ability_ordinal,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("variable battery choice: {outcome:?}");
    };
    assert_eq!(choice.variables[0].id, VariableId(0));
    assert_eq!(choice.variables[0].minimum, 0_i64.into());
    assert_eq!(choice.variables[0].maximum, 2_i64.into());
    let answer = choice
        .choose(VariableId(0), 2_i64.into())
        .expect("remove two");
    committed(&engine.submit(meta(&engine, player, command), answer));
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .expect("battery")
            .counters
            .get(&super::super::CHARGE_COUNTER)
            .map_or(0, |count| count.get()),
        0
    );
    let black = engine
        .player(player)
        .expect("player")
        .mana
        .iter()
        .filter(|unit| unit.kind == super::ManaKind::Black)
        .map(|unit| unit.amount.get())
        .sum::<i64>();
    assert_eq!(black, 3);
}
