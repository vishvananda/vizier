use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Capability, Operation, Program, Register, ValueType};

pub(crate) fn lower_program(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let effect_spec = primary_spec(spec)?;
    let Some(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        count: NumberExpr::Constant(count),
        ..
    })) = spec.effects.last()
    else {
        return None;
    };
    if matches!(
        effect_spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::DistributeCounters { .. }
        )]
    ) {
        return None;
    }
    let program = super::lower_one_effect_spec(&effect_spec)?;
    // Interactive primary effects have their own resolution staging owners.
    // Scry suspends within its typed action, so evaluation resumes at this draw.
    // Other interactive primary effects keep their own resolution staging owners.
    if program
        .required_capabilities
        .contains(&Capability::PlayerDecision)
        && !matches!(
            effect_spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard { .. })
                    | EffectSpec::CounterTargetUnlessControllerPays(_)
                    | EffectSpec::TimeTravel { .. }
                    | EffectSpec::Proliferate { .. }
                    | EffectSpec::ReorderRegionTop {
                        destination: Some(_),
                        ..
                    }
            ]
        )
        && !matches!(effect_spec.effects.as_slice(), [effect]
            if crate::compiler_ordered_zones::scry_count(effect).is_some())
        || !matches!(program.operations.last(), Some(Operation::Return))
    {
        return None;
    }

    append_draw(program, &spec.targets, *count)
}

/// Append a draw after the primary program, including its last decision.
pub(crate) fn append_draw(
    mut program: Program,
    targets: &[crate::TargetSpec],
    count: i64,
) -> Option<Program> {
    let mut next_index = next_register_index(&program)?;
    // Runtime binds player parameters to remaining player targets before
    // falling back to the controller. Reuse only a parameter after all targets.
    let mut remaining_targets = targets
        .iter()
        .map(|target| usize::from(target.maximum))
        .sum::<usize>();
    let controller = program
        .parameters
        .iter()
        .find(|parameter| {
            if matches!(parameter.value_type, ValueType::Player | ValueType::Target) {
                if remaining_targets == 0 {
                    return parameter.value_type == ValueType::Player;
                }
                remaining_targets -= 1;
            }
            false
        })
        .copied();
    let player = if let Some(controller) = controller {
        controller
    } else {
        let player = Register::new(next_index, ValueType::Player);
        next_index = next_index.checked_add(1)?;
        program.parameters.push(player);
        player
    };
    let count_register = Register::new(next_index, ValueType::Int);
    program.operations.pop();
    program.operations.extend([
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs: vec![player, count_register],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::DrawProposal);
    Some(program)
}

pub(crate) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != AbilityKind::Spell || spec.effects.len() < 2 {
        return None;
    }
    let Some(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        count: NumberExpr::Constant(count),
        recipient: EffectRecipient::AbilityController,
    })) = spec.effects.last()
    else {
        return None;
    };
    if *count <= 0 {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects.pop();
    if primary.effects.len() != 1
        && !crate::compiler_tap_next_untap::is_pair(&primary.effects)
        && !matches!(
            primary.effects.as_slice(),
            [EffectSpec::Pump { .. }, EffectSpec::GrantKeyword { .. }]
                | [
                    EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        recipient: EffectRecipient::Target,
                        ..
                    }),
                    EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        recipient: EffectRecipient::AbilityController,
                        ..
                    })
                ]
                | [
                    EffectSpec::LoseLife {
                        recipient: EffectRecipient::Target,
                        ..
                    },
                    EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                        recipient: EffectRecipient::AbilityController,
                        ..
                    })
                ]
        )
    {
        return None;
    }
    Some(primary)
}

pub(crate) fn next_register_index(program: &Program) -> Option<u16> {
    let mut maximum = program
        .parameters
        .iter()
        .map(|p| p.index)
        .max()
        .unwrap_or(0);
    include_operation_registers(&mut maximum, &program.operations)?;
    maximum.checked_add(1)
}

fn include_operation_registers(maximum: &mut u16, operations: &[Operation]) -> Option<()> {
    for operation in operations {
        match operation {
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstDuration { out, .. }
            | Operation::ConstScheduleBoundary { out, .. }
            | Operation::ConstEntryValueDomain { out, .. }
            | Operation::ConstVoteDomain { out, .. }
            | Operation::ConstCapturedRule { out, .. }
            | Operation::ConstCombatMembership { out, .. }
            | Operation::ConstSubtype { out, .. }
            | Operation::LoadCapture { out, .. } => include_maximum_register(maximum, *out),
            Operation::AsObjectSet { out, input }
            | Operation::AsTarget { out, input }
            | Operation::CheckedNegate { out, input } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *input);
            }
            Operation::Query { out, inputs, .. }
            | Operation::Select { out, inputs, .. }
            | Operation::CountMoves { out, inputs, .. }
            | Operation::ProposeEventWithResult { out, inputs, .. }
            | Operation::IntegerFunction { out, inputs, .. } => {
                include_maximum_register(maximum, *out);
                include_registers(maximum, inputs);
            }
            Operation::AggregateObjects { out, objects, .. } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *objects);
            }
            Operation::SelectMatching {
                out,
                objects,
                inputs,
                ..
            }
            | Operation::SelectEntering {
                out,
                objects,
                inputs,
                ..
            } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *objects);
                include_registers(maximum, inputs);
            }
            Operation::ResolveRegion { out, owner, .. } => {
                include_maximum_register(maximum, *out);
                if let Some(owner) = owner {
                    include_maximum_register(maximum, *owner);
                }
            }
            Operation::ValidateTarget { target, .. } => include_maximum_register(maximum, *target),
            Operation::CalculateCost { out, base, payer } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *base);
                include_maximum_register(maximum, *payer);
            }
            Operation::PayCost { out, cost, payer } => {
                include_maximum_register(maximum, *out);
                if let Some(of) = cost.of {
                    include_maximum_register(maximum, of);
                }
                if let Some(generic) = cost.generic {
                    include_maximum_register(maximum, generic);
                }
                include_maximum_register(maximum, *payer);
            }
            Operation::ChooseOutsideCard {
                player,
                inputs,
                also,
                ..
            } => {
                include_maximum_register(maximum, *player);
                include_registers(maximum, inputs);
                if let Some(also) = also {
                    include_maximum_register(maximum, *also);
                }
            }
            Operation::Choose {
                out,
                player,
                options,
                ..
            } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *player);
                include_maximum_register(maximum, *options);
            }
            Operation::Capture { value, .. } => include_maximum_register(maximum, *value),
            Operation::CheckedSubtractFloorZero { out, left, right }
            | Operation::CheckedAdd { out, left, right }
            | Operation::CheckedSubtract { out, left, right }
            | Operation::CompareInt {
                out, left, right, ..
            }
            | Operation::CheckedMultiply { out, left, right } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *left);
                include_maximum_register(maximum, *right);
            }
            Operation::CheckedDivide {
                out,
                dividend,
                divisor,
                ..
            } => {
                include_maximum_register(maximum, *out);
                include_maximum_register(maximum, *dividend);
                include_maximum_register(maximum, *divisor);
            }
            Operation::ProposeEvent { inputs, .. }
            | Operation::ApplyAction { inputs, .. }
            | Operation::EmitContribution { inputs, .. }
            | Operation::EmitSpellCostAdjustment { inputs, .. }
            | Operation::ChangeSpell { inputs, .. }
            | Operation::EmitGraveyardExile { inputs, .. }
            | Operation::EmitPlayPermission { inputs, .. }
            | Operation::EmitProtection { inputs, .. }
            | Operation::EmitProhibition { inputs, .. }
            | Operation::EmitRestriction { inputs, .. } => include_registers(maximum, inputs),
            Operation::EmitDamageRule { rule } => {
                for register in rule.inputs() {
                    include_maximum_register(maximum, *register);
                }
            }
            Operation::ProposeZoneMoveThen { inputs, operations } => {
                include_registers(maximum, inputs);
                include_operation_registers(maximum, operations)?;
            }
            Operation::ReplaceDamage {
                proposal,
                new_amount,
            } => {
                include_maximum_register(maximum, *proposal);
                include_maximum_register(maximum, *new_amount);
            }
            Operation::NativeCall { inputs, output, .. } => {
                include_registers(maximum, inputs);
                if let Some(output) = output {
                    include_maximum_register(maximum, *output);
                }
            }
            Operation::If {
                condition,
                then_operations,
                else_operations,
            } => {
                include_maximum_register(maximum, *condition);
                include_operation_registers(maximum, then_operations)?;
                include_operation_registers(maximum, else_operations)?;
            }
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            } => {
                include_maximum_register(maximum, *collection);
                include_maximum_register(maximum, *item);
                include_operation_registers(maximum, operations)?;
            }
            Operation::Simultaneous { operations, .. } => {
                include_operation_registers(maximum, operations)?;
            }
            Operation::Return | Operation::Fail { .. } => {}
        }
    }
    Some(())
}

fn include_registers(maximum: &mut u16, registers: &[Register]) {
    if let Some(index) = registers.iter().map(|register| register.index).max() {
        *maximum = (*maximum).max(index);
    }
}

fn include_maximum_register(maximum: &mut u16, register: Register) {
    *maximum = (*maximum).max(register.index);
}

#[cfg(test)]
mod tests {
    use vizier_rules::{Operation, ProposalKind};

    #[test]
    fn cantrip_origin_refuses_a_redirected_draw_recipient() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ca12",
            "name": "Generic Draw Contract", "layout": "normal",
            "type_line": "Instant", "oracle_text": "Target player gains 2 life.\nDraw a card.",
        })
        .to_string();
        let compiled =
            crate::compiler::compile_oracle_fixture(&source, &ruleset).expect("compiled");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let mut catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
        let card = catalog.cards[0].id;
        let policy = crate::ReminderPolicy::None;
        assert!(
            crate::RulesTextRenderer::new(&catalog, policy)
                .render_card(card)
                .is_complete()
        );

        let id = catalog.abilities[0]
            .programs
            .resolution
            .expect("resolution");
        let program = &mut catalog.programs[usize::try_from(id.index()).expect("index")];
        let target_player = program.parameters[0];
        let inputs = program
            .operations
            .iter_mut()
            .find_map(|operation| match operation {
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                } => Some(inputs),
                _ => None,
            })
            .expect("draw");
        inputs[0] = target_player;
        // Display is retained independently of the executable program.
        assert!(
            crate::RulesTextRenderer::new(&catalog, policy)
                .render_card(card)
                .is_complete()
        );
        let mut changed = compiled;
        let program = &mut changed.abilities[0].program;
        let target_player = program.parameters[0];
        let inputs = program
            .operations
            .iter_mut()
            .find_map(|operation| match operation {
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                } => Some(inputs),
                _ => None,
            })
            .expect("draw");
        inputs[0] = target_player;
        assert!(changed.validate_sources().is_err());
        assert!(crate::draft_evidence(&[changed]).is_err());
    }
}

#[cfg(test)]
pub(crate) mod sequence_tests {
    use crate::compiler_ruleset::default_ruleset;
    use vizier_rules::{Operation, ProposalKind};

    pub(crate) fn assert_controller_draw_sequence_contract() {
        packet_spell_clauses_compose_with_the_controller_draw_in_order();
        composed_primary_and_draw_primary_are_not_swallowed();
    }

    fn source(type_line: &str, oracle_text: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d006",
            "name": "Generic Controller Draw Followup",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": type_line,
            "oracle_text": oracle_text,
        })
        .to_string()
    }

    fn packet_spell_clauses_compose_with_the_controller_draw_in_order() {
        let ruleset = default_ruleset().expect("ruleset");
        for (type_line, oracle_text) in [
            (
                "Instant",
                "Target creature gets -1/-0 until end of turn.\nDraw a card.",
            ),
            (
                "Instant",
                "Target creature gets -2/-0 until end of turn.\nDraw a card.",
            ),
            ("Sorcery", "Target player discards a card.\nDraw a card."),
            ("Sorcery", "Target player gains 4 life.\nDraw a card."),
            ("Instant", "Target player mills two cards.\nDraw a card."),
            ("Instant", "Untap target creature.\nDraw a card."),
        ] {
            let compiled = crate::compile_oracle_fixture(&source(type_line, oracle_text), &ruleset)
                .expect("composed card compiles");
            assert_eq!(compiled.abilities.len(), 1, "{oracle_text}");
            let ability = &compiled.abilities[0];
            assert_eq!(ability.spec.targets.len(), 1, "{oracle_text}");
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )));

            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source(type_line, oracle_text), &evidence)
                    .expect("artifact");
            let pack = crate::load_cardpack(&bytes).expect("decoded artifact");
            assert_eq!(
                crate::encode_cardpack(&pack).expect("re-encoded artifact"),
                bytes
            );
            let catalog = &pack.catalog;
            crate::catalog_ability_shapes(catalog).expect("typed decode");
            let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(catalog).expect("rendered text"),
                oracle_text
            );
        }
    }

    fn composed_primary_and_draw_primary_are_not_swallowed() {
        let ruleset = default_ruleset().unwrap();
        for (text, expected_draws) in [
            ("Target player gains 4 life.\nDraw a card.\nDraw a card.", 2),
            ("Draw a card.\nDraw a card.", 2),
        ] {
            let card = crate::compile_oracle_fixture(&source("Sorcery", text), &ruleset).unwrap();
            let program = &card.abilities[0].program;
            assert_eq!(
                program
                    .operations
                    .iter()
                    .filter(|op| matches!(
                        op,
                        Operation::ProposeEvent {
                            kind: ProposalKind::Draw,
                            ..
                        }
                    ))
                    .count(),
                expected_draws
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}

#[cfg(test)]
#[path = "compiler_draw_composition_tests.rs"]
pub(crate) mod composition_tests;

#[cfg(test)]
#[path = "compiler_spell_cantrip_surveil_tests.rs"]
pub(crate) mod surveil_tests;

#[cfg(test)]
#[test]
fn object_set_cantrip_preserves_primary_parameters_and_rendering() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ca12",
        "name": "Generic Combat Cantrip", "layout": "normal",
        "type_line": "Instant", "mana_cost": "{2}{U}",
        "oracle_text": "Attacking creatures get -2/-0 until end of turn.\nDraw a card."
    });
    let ruleset = crate::default_ruleset().unwrap();
    let mut other = source.clone();
    other["oracle_id"] = serde_json::json!("00000000-0000-4000-8000-00000000ca13");
    other["name"] = serde_json::json!("Generic Target Cantrip");
    other["oracle_text"] =
        serde_json::json!("Target creature gets +1/+1 until end of turn.\nDraw a card.");
    let cards = [&source, &other]
        .into_iter()
        .map(|source| crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap())
        .collect::<Vec<_>>();
    let ruleset = crate::ruleset_for_cards(&ruleset, &cards).unwrap();
    let catalog = crate::build_catalog(cards, &ruleset).unwrap();
    let before = catalog.canonical_hash();
    let renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
    for _ in 0..2 {
        for (card, source) in catalog.cards.iter().zip([&source, &other]) {
            let report = renderer.render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                source["oracle_text"].as_str().unwrap()
            );
        }
    }
    assert_eq!(catalog.canonical_hash(), before);
}
