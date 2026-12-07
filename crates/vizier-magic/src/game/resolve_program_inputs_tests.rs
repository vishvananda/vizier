use super::spell_program_inputs;
use crate::CardPack;
use crate::game::evaluator::RuntimeValue;
use crate::state::{StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId};
use vizier_core::{ObjectId, PlayerId};

fn choices(targets: Vec<TargetRef>) -> StackChoices {
    StackChoices {
        target_groups: vec![TargetGroup {
            occurrence: TargetOccurrenceId(1),
            restriction: TargetSpecId(1),
            targets,
        }],
        ..StackChoices::default()
    }
}

fn target_set_tap_draw_binds_controller_without_consuming_creature_targets() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000009272","name":"Generic Tap and Draw","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Tap up to two target creatures.\nDraw a card."}"#).expect("pack");
    let ability = &pack.catalog().abilities[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.expect("resolution"))
        .expect("program");
    let controller = PlayerId(1);
    let targets = [
        TargetRef::Object(ObjectId::from_parts(1, 1)),
        TargetRef::Object(ObjectId::from_parts(2, 1)),
    ];
    for count in 0..=2 {
        let selected = choices(targets[..count].to_vec());
        assert_eq!(
            spell_program_inputs(program, ability, &selected, controller),
            Some(vec![
                RuntimeValue::Ability(ability.id),
                RuntimeValue::Player(controller),
            ])
        );
        assert_eq!(selected.targets().count(), count);
    }
}

fn validated_player_operand_binds_announced_player_and_rejects_object() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000009273","name":"Generic Player Draw","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target player draws a card."}"#).expect("pack");
    let ability = &pack.catalog().abilities[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.expect("resolution"))
        .expect("program");
    assert_eq!(
        spell_program_inputs(
            program,
            ability,
            &choices(vec![TargetRef::Player(PlayerId(2))]),
            PlayerId(1)
        ),
        Some(vec![RuntimeValue::Player(PlayerId(2))])
    );
    assert_eq!(
        spell_program_inputs(
            program,
            ability,
            &choices(vec![TargetRef::Object(ObjectId::from_parts(1, 1))]),
            PlayerId(1)
        ),
        None
    );
}

fn implicit_player_target_keeps_its_announced_player_before_controller() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000009274","name":"Generic Library Inspection","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#).expect("pack");
    let ability = &pack.catalog().abilities[0];
    let program = pack
        .catalog()
        .program(ability.programs.resolution.expect("resolution"))
        .expect("program");
    assert_eq!(
        spell_program_inputs(
            program,
            ability,
            &choices(vec![TargetRef::Player(PlayerId(2))]),
            PlayerId(1)
        ),
        Some(vec![
            RuntimeValue::Player(PlayerId(2)),
            RuntimeValue::Player(PlayerId(1))
        ])
    );
}

pub(crate) fn assert_spell_player_inputs_contract() {
    target_set_tap_draw_binds_controller_without_consuming_creature_targets();
    validated_player_operand_binds_announced_player_and_rejects_object();
    implicit_player_target_keeps_its_announced_player_before_controller();
}
