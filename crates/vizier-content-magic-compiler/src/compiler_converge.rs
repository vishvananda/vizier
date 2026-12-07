//! Converge is an ability word; its shared value is actual casting payment history.
use crate::{AbilityAst, AbilitySpec, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, QueryKind, Register, ValueType};

pub(crate) fn bind_first_effect(
    mut ast: AbilityAst,
    mechanic: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let effects = match &mut ast {
        AbilityAst::StaticEffects { effects, .. } => effects,
        AbilityAst::SpellEffects(spell) => &mut spell.effects,
        _ => return None,
    };
    let effect = effects.first_mut()?;
    *effect = EffectSpec::ManaColorsSpent {
        effect: Box::new(effect.clone()),
    };
    Some((ast, "mana.colors_spent", mechanic))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_converge_entry_draw::lower(spec) {
        return Some(program);
    }
    let [EffectSpec::ManaColorsSpent { effect }, rest @ ..] = spec.effects.as_slice() else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects = vec![effect.as_ref().clone()];
    let mut program = crate::compiler::lower_spec(&ordinary);
    if !rest.is_empty() {
        ordinary.effects = rest.to_vec();
        let next = crate::compiler::lower_spec(&ordinary);
        let operations = crate::compiler_program_sequence::bind(&mut program, next)?;
        if program.operations.pop()? != Operation::Return {
            return None;
        }
        program.operations.extend(operations);
    }
    let count = match effect.as_ref() {
        EffectSpec::EntersWithCounters {
            count: crate::EntryCounterAmount::Expression(_),
            ..
        }
        | EffectSpec::CreateToken { .. } => {
            let count = Register::new(2, ValueType::Int);
            let operation = program.operations.iter_mut().find(|op| {
                matches!(op,
                Operation::ConstInt { out, value: 1 } if *out == count)
            })?;
            *operation = count_query(count);
            count
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard { .. }) => {
            let count = Register::new(1, ValueType::Int);
            let player = program.parameters[0];
            program.operations = vec![
                Operation::ValidateTarget {
                    target: player,
                    target_spec: 1,
                },
                count_query(count),
                Operation::ApplyAction {
                    kind: ActionKind::TargetHandDiscardByChooser,
                    inputs: vec![player, player, count],
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ];
            program
                .required_capabilities
                .remove(&Capability::CoreAction(ActionKind::DiscardChosen));
            program.required_capabilities.insert(Capability::CoreAction(
                ActionKind::TargetHandDiscardByChooser,
            ));
            program
                .required_capabilities
                .insert(Capability::DiscardProposal);
            count
        }
        consumer => {
            let count = crate::compiler_converge_consumers::amount(&program, consumer)?;
            let operation = program.operations.iter_mut().find(|operation| {
                matches!(operation, Operation::ConstInt { out, value: 1 } if *out == count)
            })?;
            *operation = count_query(count);
            count
        }
    };
    debug_assert_eq!(count.value_type, ValueType::Int);
    program.required_capabilities.insert(Capability::StateQuery);
    Some(program)
}

fn count_query(out: Register) -> Operation {
    Operation::Query {
        out,
        kind: QueryKind::SpellManaColorsSpent,
        inputs: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn compiles_generic_converge_forms_and_refuses_near_misses() {
        crate::compiler_converge_crystal_tests::crystal_entry_and_counter_cost_compose_and_round_trip();
        crate::compiler_converge_consumers::tests::payment_consumers_compile_render_and_roundtrip_without_card_identity();
        crate::compiler_converge_consumers::tests::entry_draw_captures_casting_predecessor_and_guards_discard_by_actual_draws();
        let rules = crate::default_ruleset().unwrap();
        for (ty, text) in [
            (
                "Creature",
                "Converge — This creature enters with a +1/+1 counter on it for each color of mana spent to cast it.",
            ),
            (
                "Sorcery",
                "Converge — Create a 2/2 blue Drake creature token for each color of mana spent to cast this spell.",
            ),
            (
                "Sorcery",
                "Converge — Target player discards X cards, where X is the number of colors of mana spent to cast this spell.",
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000c01",
                "name":"Generic Paid Colors", "layout":"normal", "mana_cost":"{4}{G}",
                "type_line":ty, "power":"1", "toughness":"2", "oracle_text":text, "keywords":["Converge"]});
            let compiled = crate::compile_json_line(&source.to_string(), &rules).unwrap();
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        Operation::Query {
                            kind: QueryKind::SpellManaColorsSpent,
                            ..
                        }
                    ))
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let decoded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(decoded.catalog.programs, catalog.programs);
            let report =
                crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
                    .render_card(decoded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&decoded.catalog).unwrap(), text);
            assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        }
        crate::compiler_converge_render_tests::assert_rendering_preserves_ability_word_presence();
    }
}
