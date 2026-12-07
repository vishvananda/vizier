use std::collections::BTreeSet;

use crate::EntryCharacteristicsOptionSpec;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn enters_choose_values_program(choices: &[crate::EntryValueKind]) -> Option<Program> {
    if !(1..=16).contains(&choices.len()) {
        return None;
    }
    let mut program = entry_decision_program(ActionKind::ChooseEntryValue);
    program.operations.clear();
    for (index, choice) in choices.iter().enumerate() {
        let domain = Register::new(u16::try_from(index).ok()?, ValueType::EntryValueDomain);
        program.operations.push(Operation::ConstEntryValueDomain {
            out: domain,
            value: *choice,
        });
        program.operations.push(Operation::ApplyAction {
            kind: ActionKind::ChooseEntryValue,
            inputs: vec![domain],
            continuation_slot: Some(u16::try_from(index).ok()?),
            item_bound: 1,
        });
    }
    program.operations.push(Operation::Return);
    Some(program)
}

pub(super) fn enters_choose_characteristics_program(
    options: &[EntryCharacteristicsOptionSpec],
) -> Option<Program> {
    if !(2..=16).contains(&options.len()) {
        return None;
    }
    let mut operations = Vec::with_capacity(options.len() * 6 + 2);
    for (index, option) in options.iter().enumerate() {
        let base = u16::try_from(index.checked_mul(5)?).ok()?;
        let power = Register::new(base, ValueType::Int);
        let toughness = Register::new(base.checked_add(1)?, ValueType::Int);
        let add_subtype = Register::new(base.checked_add(2)?, ValueType::Bool);
        let subtype = Register::new(base.checked_add(3)?, ValueType::Subtype);
        let keywords = Register::new(base.checked_add(4)?, ValueType::Int);
        let keyword_mask = option.keywords.iter().try_fold(0_i64, |mask, keyword| {
            let shift = u32::try_from(keyword.runtime_tag().checked_sub(1)?).ok()?;
            mask.checked_add(1_i64.checked_shl(shift)?)
        })?;
        operations.extend([
            Operation::ConstInt {
                out: power,
                value: option.power,
            },
            Operation::ConstInt {
                out: toughness,
                value: option.toughness,
            },
            Operation::ConstBool {
                out: add_subtype,
                value: option.add_subtype.is_some(),
            },
            Operation::ConstSubtype {
                out: subtype,
                value: option
                    .add_subtype
                    .clone()
                    .unwrap_or_else(|| "Wall".to_owned()),
            },
            Operation::ConstInt {
                out: keywords,
                value: keyword_mask,
            },
            Operation::ApplyAction {
                kind: ActionKind::DefineEntryCharacteristicsOption,
                inputs: vec![power, toughness, add_subtype, subtype, keywords],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryCharacteristics,
            inputs: Vec::new(),
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::DefineEntryCharacteristicsOption),
            Capability::CoreAction(ActionKind::ChooseEntryCharacteristics),
        ]),
        operations,
    })
}

fn entry_decision_program(kind: ActionKind) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntryValueKind, StaticOperation};

    fn source(clause: &str, index: usize) -> String {
        serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{index:012}"),
            "name": format!("Independent Entry Source {index}"),
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": "Enchantment",
            "oracle_text": clause,
        })
        .to_string()
    }

    #[test]
    fn ordered_entry_values_compile_round_trip_and_render_without_source() {
        crate::compiler_chosen_creature_type::tests::chosen_creature_type_compiles_and_roundtrips_cost_variants();
        crate::compiler_chosen_type_pump::tests::chosen_type_bonuses_lower_with_controller_scope_and_typed_choices();
        crate::compiler_creature_type_choice_tests::creature_type_declarations_lower_link_and_render_across_identities();
        for (index, (words, choices)) in [
            ("an opponent", vec![EntryValueKind::Opponent]),
            ("a color", vec![EntryValueKind::Color]),
            ("a basic land type", vec![EntryValueKind::BasicLandType]),
            (
                "a basic land type, a color, and an opponent",
                vec![
                    EntryValueKind::BasicLandType,
                    EntryValueKind::Color,
                    EntryValueKind::Opponent,
                ],
            ),
            (
                "a color and an opponent",
                vec![EntryValueKind::Color, EntryValueKind::Opponent],
            ),
            (
                "two basic land types",
                vec![EntryValueKind::BasicLandType, EntryValueKind::BasicLandType],
            ),
            (
                "an opponent, a color, and an opponent",
                vec![
                    EntryValueKind::Opponent,
                    EntryValueKind::Color,
                    EntryValueKind::Opponent,
                ],
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let clause = format!("As this enchantment enters, choose {words}.");
            let source = source(&clause, index);
            let ruleset = crate::default_ruleset().unwrap();
            let card = crate::compile_json_line(&source, &ruleset).unwrap();
            let program = &card.abilities[0].program;
            ruleset.verify(program).unwrap();
            assert_eq!(
                crate::decode_static_operation(program),
                Ok(StaticOperation::EntersChooseValues {
                    choices: choices.clone()
                })
            );
            assert_eq!(program.operations.len(), choices.len() * 2 + 1);
            for (ordinal, choice) in choices.iter().enumerate() {
                let domain =
                    Register::new(u16::try_from(ordinal).unwrap(), ValueType::EntryValueDomain);
                assert_eq!(
                    program.operations[ordinal * 2],
                    Operation::ConstEntryValueDomain {
                        out: domain,
                        value: *choice,
                    }
                );
                assert!(
                    matches!(&program.operations[ordinal * 2 + 1], Operation::ApplyAction {kind: ActionKind::ChooseEntryValue, inputs, continuation_slot: Some(slot), item_bound: 1}
                    if inputs.as_slice() == [domain] && usize::from(*slot) == ordinal)
                );
            }
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, clause);
        }
    }

    #[test]
    fn entry_values_reject_incomplete_unbounded_or_malformed_declarations() {
        crate::compiler_creature_type_choice_tests::creature_type_entry_parser_refuses_triggered_alternatives_and_trailing_text();
        let ruleset = crate::default_ruleset().unwrap();
        for clause in [
            "As this enchantment enters, choose a color and.",
            "As this enchantment enters, choose a color or an opponent.",
            "As this enchantment enters, choose a color. Draw a card later.",
            "As this enchantment enters, choose a colorless color.",
            "As this enchantment enters, choose a basic land type or a color.",
            "As this enchantment enters, choose a basic land type and.",
            "As this enchantment enters, choose a basic land type. Draw a card later.",
        ] {
            assert!(
                crate::compile_oracle_fixture(&source(clause, 10), &ruleset).is_err(),
                "{clause}"
            );
        }
        assert!(enters_choose_values_program(&[]).is_none());
        assert!(enters_choose_values_program(&[EntryValueKind::Color; 17]).is_none());
        let valid =
            enters_choose_values_program(&[EntryValueKind::Color, EntryValueKind::Opponent])
                .unwrap();
        for change in 0..5 {
            let mut program = valid.clone();
            match change {
                0 => {
                    program.operations.pop();
                }
                1 => program.kind = ProgramKind::Resolution,
                2 => {
                    if let Operation::ApplyAction {
                        continuation_slot, ..
                    } = &mut program.operations[3]
                    {
                        *continuation_slot = Some(0);
                    }
                }
                3 => {
                    if let Operation::ApplyAction { item_bound, .. } = &mut program.operations[1] {
                        *item_bound = 2;
                    }
                }
                4 => {
                    if let Operation::ApplyAction { inputs, .. } = &mut program.operations[1] {
                        inputs.push(Register::new(0, ValueType::Int));
                    }
                }
                _ => unreachable!(),
            }
            assert!(
                crate::decode_static_operation(&program).is_err(),
                "change {change}"
            );
        }
        let mut missing = valid;
        missing
            .required_capabilities
            .remove(&Capability::CoreAction(ActionKind::ChooseEntryValue));
        assert!(ruleset.verify(&missing).is_err());
    }
}
