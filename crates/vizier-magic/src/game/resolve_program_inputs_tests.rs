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

#[test]
fn lantern_flare_paid_mode_binds_only_its_canonical_announced_x() {
    use crate::state::{ModeId, ObjectReference, VariableId};
    use vizier_rules::{Operation, ProposalKind, ValueType};

    let pack = CardPack::from_json_lines(r#"{"oracle_id":"06a1c404-d76f-4206-8740-7ad7488fac33","name":"Lantern Flare","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","keywords":["Cleave"],"oracle_text":"Cleave {X}{R}{W} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]"}"#).expect("printed casting forms");
    let ability = pack
        .catalog()
        .abilities
        .iter()
        .find(|ability| {
            ability
                .mode_choice
                .as_ref()
                .is_some_and(|choice| choice.cleave.is_some())
        })
        .expect("cleave ability");
    let forms = ability.mode_choice.as_ref().unwrap();
    let mode = forms.modes.iter().find(|mode| mode.ordinal == 2).unwrap();
    let program = pack.catalog().program(mode.program).unwrap();
    let x_registers: Vec<_> = program
        .parameters
        .iter()
        .filter(|p| p.value_type == ValueType::Int)
        .copied()
        .collect();
    let [x_register] = x_registers.as_slice() else {
        panic!("one paid X input");
    };
    for kind in [ProposalKind::Damage, ProposalKind::LifeChange] {
        assert!(
            program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: actual, inputs, .. }
                if *actual == kind && inputs.get(1) == Some(x_register))),
            "{kind:?}: {program:?}"
        );
    }
    let mut local_ability = ability.clone();
    local_ability.targets.clone_from(&mode.targets);
    local_ability
        .token_definitions
        .clone_from(&mode.token_definitions);
    let target = TargetRef::Object(ObjectId::from_parts(2, 1));
    let source = ObjectReference::Live(ObjectId::from_parts(3, 1));
    let mut announced = choices(vec![target.clone()]);
    announced.modes = vec![ModeId(2)];
    let bind = |program: &vizier_rules::Program, announced: &StackChoices| {
        super::spell_mode_program_inputs_for_source(
            pack.catalog(),
            program,
            ability,
            &local_ability,
            announced,
            PlayerId(1),
            &source,
        )
    };
    assert!(bind(program, &announced).is_none());
    announced.variables.insert(VariableId(1), 3.into());
    assert!(bind(program, &announced).is_none());
    announced.variables.clear();
    for x in [0_i64, 3] {
        announced.variables.insert(VariableId(0), x.into());
        let inputs = bind(program, &announced).expect("canonical X");
        assert!(inputs.contains(&RuntimeValue::Int(x)));
        assert!(inputs.contains(&RuntimeValue::Target(target.clone())));
        assert!(inputs.contains(&RuntimeValue::Player(PlayerId(1))));
    }
    announced.variables.insert(VariableId(1), 4.into());
    assert!(bind(program, &announced).is_none());
    announced.variables.remove(&VariableId(1));
    announced.variables.insert(VariableId(0), (-1).into());
    assert!(bind(program, &announced).is_none());
    announced.variables.insert(VariableId(0), 1.into());
    announced.modes = vec![ModeId(2), ModeId(2)];
    assert!(bind(program, &announced).is_none());
    announced.modes = vec![ModeId(2)];
    let mut extra_input = program.clone();
    extra_input.parameters.push(*x_register);
    assert!(bind(&extra_input, &announced).is_none());
    let mut missing_input = program.clone();
    missing_input
        .parameters
        .retain(|p| p.value_type != ValueType::Int);
    assert!(bind(&missing_input, &announced).is_none());

    let normal = forms.modes.iter().find(|mode| mode.ordinal == 1).unwrap();
    let normal_program = pack.catalog().program(normal.program).unwrap();
    let mut normal_ability = ability.clone();
    normal_ability.targets.clone_from(&normal.targets);
    normal_ability
        .token_definitions
        .clone_from(&normal.token_definitions);
    let mut normal_choices = choices(vec![target]);
    normal_choices.modes = vec![ModeId(1)];
    let bind_normal = |program: &vizier_rules::Program, choices: &StackChoices| {
        super::spell_mode_program_inputs_for_source(
            pack.catalog(),
            program,
            ability,
            &normal_ability,
            choices,
            PlayerId(1),
            &source,
        )
    };
    assert!(bind_normal(normal_program, &normal_choices).is_some());
    assert!(bind_normal(program, &normal_choices).is_none());
    normal_choices.variables.insert(VariableId(0), 1.into());
    assert!(bind_normal(normal_program, &normal_choices).is_none());
}
