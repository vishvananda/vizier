use super::*;
use crate::{DefinitionCatalog, NumberVariable, RulesTextToken, TargetPredicate};
use vizier_content_magic::TargetChooser;
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, Register, ValueType};

const PLAIN: &str = "Counter target spell unless its controller pays {1}.";
const ALTERNATIVES: &str =
    "Counter target black spell unless that spell's controller pays {B} or {3}.";
const ACTIVATED_ALTERNATIVES: &str =
    "{1}{B}: Counter target black spell unless that spell's controller pays {B} or {3}.";
const ACTIVATED_GENERIC: &str = "{U}, {T}: Counter target spell unless its controller pays {1}.";
const POWER_SINK: &str = "Counter target spell unless its controller pays {X}. If that player doesn't, they tap all lands with mana abilities they control and lose all unspent mana.";

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000397",
        "name": "Generic Payment Counter",
        "layout": "normal",
        "mana_cost": "{X}{U}",
        "type_line": "Instant",
        "oracle_text": text,
    })
    .to_string()
}

fn activated_source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000398",
        "name": "Generic Activated Payment Counter",
        "layout": "normal",
        "mana_cost": "{2}{B}",
        "type_line": "Creature — Thrull Wizard",
        "oracle_text": text,
        "power": "1",
        "toughness": "1",
    })
    .to_string()
}

fn catalog(text: &str) -> DefinitionCatalog {
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source(text), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    crate::build_catalog(vec![compiled], &linked).unwrap()
}

fn program(catalog: &mut DefinitionCatalog) -> &mut Program {
    let id = catalog.abilities[0].programs.resolution.unwrap();
    &mut catalog.programs[usize::try_from(id.index()).unwrap()]
}

fn rendered_text(catalog: &DefinitionCatalog) -> String {
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let card = &catalog.cards[0];
    let face = catalog.face(card.default_face).unwrap();
    let canonical = renderer.render_card(card.id);
    let current = renderer.render_current(face.name, &face.abilities, &card.keywords, &[]);
    assert!(canonical.is_complete(), "{:?}", canonical.errors);
    assert!(current.is_complete(), "{:?}", current.errors);
    let text = canonical.plain_text(catalog).unwrap();
    assert_eq!(current.plain_text(catalog).unwrap(), text);
    text
}

fn assert_rejected(catalog: &DefinitionCatalog) {
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    let card = &catalog.cards[0];
    let face = catalog.face(card.default_face).unwrap();
    assert!(!renderer.render_card(card.id).is_complete());
    assert!(
        !renderer
            .render_current(face.name, &face.abilities, &card.keywords, &[])
            .is_complete()
    );
}

fn assert_rendered_payment(text: &str, amount: &NumberExpr) {
    let catalog = catalog(text);
    let rendered = rendered_text(&catalog);
    assert_eq!(rendered, text);
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.blocks.iter().flat_map(|block| &block.tokens).any(
        |token| matches!(token, RulesTextToken::Number(number) if &number.expression == amount)
    ));
}

#[test]
fn counter_payment_renders_typed_amounts() {
    for value in [0, 1, 5, i64::from(u32::MAX)] {
        assert_rendered_payment(
            &PLAIN.replace("{1}", &format!("{{{value}}}")),
            &NumberExpr::Constant(value),
        );
    }
    assert_rendered_payment(
        &PLAIN.replace("{1}", "{X}"),
        &NumberExpr::Variable(NumberVariable::ChosenX),
    );
}

#[test]
fn counter_payment_effective_text_uses_current_typed_amount() {
    let mut catalog = catalog(PLAIN);
    let Operation::ConstInt { value, .. } = &mut program(&mut catalog).operations[1] else {
        panic!("constant payment");
    };
    *value = i64::MAX;
    assert_eq!(
        rendered_text(&catalog),
        PLAIN.replace("{1}", &format!("{{{}}}", i64::MAX))
    );
}

#[test]
fn counter_payment_power_sink_policy_roundtrips() {
    assert_rendered_payment(POWER_SINK, &NumberExpr::Variable(NumberVariable::ChosenX));
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_json_line(&source(ALTERNATIVES), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    assert_eq!(rendered_text(&catalog), ALTERNATIVES);
    let compiled = compile_json_line(&activated_source(ACTIVATED_ALTERNATIVES), &ruleset).unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    assert_eq!(rendered_text(&catalog), ACTIVATED_ALTERNATIVES);
    for (text, alternatives) in [
        (ACTIVATED_GENERIC, None),
        (ACTIVATED_ALTERNATIVES, Some((crate::ManaColor::Black, 3))),
    ] {
        let compiled = compile_json_line(&activated_source(text), &ruleset).unwrap();
        let [crate::EffectSpec::CounterTargetUnlessControllerPays(payment)] =
            compiled.abilities[0].spec.effects.as_slice()
        else {
            panic!("activated counter payment effect");
        };
        assert_eq!(payment.mana_alternative_values(), alternatives);
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::CounterTargetUnlessControllerPays,
                        ..
                    }
                ))
        );
    }
}

#[test]
fn counter_payment_renderer_rejects_invalid_target_contracts() {
    let original = catalog(PLAIN);
    for mutation in 0..8 {
        let mut changed = original.clone();
        let ability = &mut changed.abilities[0];
        match mutation {
            0 => ability.targets[0].predicate = TargetPredicate::Player,
            1 => ability.targets[0].minimum = 0,
            2 => ability.targets[0].maximum = 2,
            3 => ability.targets[0].distinct = false,
            4 => ability.targets[0].chooser = TargetChooser::OpponentChosenByAbilityController,
            5 => ability.targets.push(ability.targets[0].clone()),
            6 => ability.targets.clear(),
            _ => ability.programs.condition = ability.programs.resolution,
        }
        assert_rejected(&changed);
    }
}

#[test]
fn counter_payment_renderer_rejects_unpaid_policy_mismatch() {
    for text in [PLAIN, POWER_SINK] {
        for flags in [1, 2, 3] {
            let mut changed = catalog(text);
            let mut ordinal = 0;
            for operation in &mut program(&mut changed).operations {
                if let Operation::ConstBool { value, .. } = operation {
                    *value ^= flags & (1 << ordinal) != 0;
                    ordinal += 1;
                }
            }
            assert_rejected(&changed);
        }
    }
}

#[test]
fn counter_payment_renderer_rejects_invalid_program_shapes() {
    let original = catalog(PLAIN);
    for mutation in 0..11 {
        let mut changed = original.clone();
        let program = program(&mut changed);
        match mutation {
            0 => {
                program.operations.remove(0);
            }
            1 => {
                program.operations[0] = Operation::ValidateTarget {
                    target: program.parameters[0],
                    target_spec: 2,
                };
            }
            2 => {
                program.operations[1] = Operation::ConstInt {
                    out: Register::new(1, ValueType::Int),
                    value: -1,
                };
            }
            _ => match mutation {
                3 => program.parameters.push(Register::new(1, ValueType::Int)),
                4 => program.operations.push(Operation::Return),
                5 => program.operations.swap(0, 1),
                6 => program.kind = ProgramKind::TriggerResolution,
                7..=9 => {
                    let Operation::ApplyAction {
                        inputs,
                        continuation_slot,
                        item_bound,
                        ..
                    } = &mut program.operations[4]
                    else {
                        panic!("counter payment action");
                    };
                    match mutation {
                        7 => *continuation_slot = None,
                        8 => *item_bound = 2,
                        _ => inputs.swap(2, 3),
                    }
                }
                _ => program.parameters.clear(),
            },
        }
        assert_rejected(&changed);
    }
    let mut chosen_x = catalog(&PLAIN.replace("{1}", "{X}"));
    program(&mut chosen_x).parameters.pop();
    assert_rejected(&chosen_x);
}

#[test]
fn counter_payment_renderer_rejects_invalid_operand_types() {
    for operand in 0..4 {
        let mut changed = catalog(PLAIN);
        let program = program(&mut changed);
        let Operation::ApplyAction { inputs, .. } = &mut program.operations[4] else {
            panic!("counter payment action");
        };
        inputs[operand].value_type = ValueType::Player;
        assert_rejected(&changed);
    }
    let mut changed = catalog(PLAIN);
    let program = program(&mut changed);
    let Operation::ConstBool { out, .. } = &mut program.operations[2] else {
        panic!("unpaid policy");
    };
    out.index = 1;
    let Operation::ApplyAction { inputs, .. } = &mut program.operations[4] else {
        panic!("counter payment action");
    };
    inputs[2].index = 1;
    assert_rejected(&changed);
}

#[test]
fn counter_payment_renderer_rejects_unrendered_ability_compositions() {
    use vizier_content_magic::{
        AbilityLink, AbilityLinkRole, AbilityTrait, AbilityZone, AdditionalCostDefinition,
        ManaKind, ResolutionSubgameDefinition, SubgameDeckSource, SubgameResultPlayers,
        TargetCountCostIncreaseDefinition,
    };

    for text in [PLAIN, POWER_SINK] {
        let original = catalog(text);
        for mutation in 0..10 {
            let mut changed = original.clone();
            let ability = &mut changed.abilities[0];
            match mutation {
                0 => ability
                    .additional_costs
                    .push(AdditionalCostDefinition::DiscardRandomCards(1)),
                1 => {
                    ability.target_count_cost_increase = Some(TargetCountCostIncreaseDefinition {
                        free_targets: 0,
                        cost: original.faces[0].mana_cost,
                    });
                }
                2 => {
                    ability.variable_mana_requirement =
                        Some(crate::ManaKindSet::singleton(ManaKind::Blue));
                }
                3 => {
                    ability.resolution_subgame = Some(ResolutionSubgameDefinition {
                        decks: SubgameDeckSource::Libraries,
                        result_players: SubgameResultPlayers::Nonwinners,
                    });
                }
                4 => {
                    ability.link = Some(AbilityLink {
                        group: 1,
                        role: AbilityLinkRole::LinkedReference,
                    });
                }
                5 => {
                    ability.traits.insert(AbilityTrait::AuraSpell);
                }
                6 => ability.traits.clear(),
                7 => ability.active_zones.zones = vec![AbilityZone::Graveyard],
                8 => ability.active_zones.zones.clear(),
                _ => ability.active_zones.zones.push(AbilityZone::Hand),
            }
            assert_rejected(&changed);
        }
    }
}
