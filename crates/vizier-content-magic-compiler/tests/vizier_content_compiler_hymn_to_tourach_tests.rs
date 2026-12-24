#![cfg(feature = "oracle-grammar")]

use vizier_content_magic_compiler::{
    AbilityKind, CompiledCard, CoverageStatus, EffectRecipient, EffectSpec, Layout, NumberExpr,
    OracleGrammarCompiler, TargetChooser, TargetSpec, TargetSpecPredicate, default_ruleset,
};
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

fn oracle_grammar() -> &'static OracleGrammarCompiler {
    OracleGrammarCompiler::shared().expect("fixture Oracle Grammar")
}

const HYMN: &str = "992d9a72-d34d-47d7-96fb-37f0efb515ef";
const ORACLE: &str = "Target player discards two cards at random.";

fn hymn_source() -> &'static str {
    include_str!("../../../fixtures/cards/sets/FEM/candidates.jsonl")
        .lines()
        .find(|line| line.contains(HYMN))
        .expect("canonical Hymn source")
}

fn assert_fixed_discard(card: &CompiledCard) {
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert!(card.coverage.diagnostics.is_empty());
    assert!(card.tokens.is_empty());
    assert_eq!(card.abilities.len(), 1);
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.kind, AbilityKind::Spell);
    assert_eq!(
        ability.spec.targets,
        [TargetSpec {
            count_binding: vizier_content_magic_compiler::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::Player,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }]
    );
    // Node lowering emits the program from the Oracle AST and records no
    // legacy effect list.
    if ability.mechanic_id != "oracle.spell" {
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::RandomDiscard {
                count: NumberExpr::Constant(2),
                recipient: EffectRecipient::Target,
            }]
        );
    }
    assert!(ability.spec.activation.is_none());
    assert!(ability.spec.additional_costs.is_empty());
    assert!(ability.spec.variable_mana_requirement.is_none());
    assert!(ability.spec.resolution_object_choice.is_none());
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    assert_eq!(
        ability.program.parameters,
        [player],
        "no chosen-X parameter"
    );
    assert_eq!(
        ability.program.operations,
        [
            Operation::ValidateTarget {
                target: player,
                target_spec: 1
            },
            Operation::ConstInt {
                out: count,
                value: 2
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardRandom,
                inputs: vec![player, count],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS
            },
            Operation::Return,
        ]
    );
    assert_eq!(
        ability.program.required_capabilities,
        [
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::DiscardRandom)
        ]
        .into_iter()
        .collect(),
        "no discard-identity decision capability"
    );
}

#[test]
fn fixed_random_discard_compiles_without_card_identity() {
    let ruleset = default_ruleset().expect("ruleset");
    let canonical = oracle_grammar()
        .compile_json_line(hymn_source(), &ruleset)
        .expect("canonical Hymn");
    assert_fixed_discard(&canonical);
    let program = &canonical.abilities[0].program;
    assert_eq!(
        ruleset.verify(program).unwrap(),
        canonical.abilities[0].verification
    );
    assert_eq!(canonical.abilities[0].verification.continuation_count, 0);
    let mut uninitialized = program.clone();
    uninitialized.operations.remove(1);
    assert!(
        ruleset.verify(&uninitialized).is_err(),
        "count must be initialized"
    );
    let mut untyped = program.clone();
    untyped.parameters[0] = Register::new(0, ValueType::Int);
    assert!(
        ruleset.verify(&untyped).is_err(),
        "recipient must remain a typed player"
    );
    let card = &canonical.card;
    assert_eq!(card.oracle_id, HYMN);
    assert_eq!(card.name, "Hymn to Tourach");
    assert_eq!(card.layout, Layout::Normal);
    assert_eq!(card.faces.len(), 1);
    let face = &card.faces[0];
    assert_eq!(face.name, card.name);
    assert_eq!(face.mana_symbols, ["B", "B"]);
    assert_eq!(face.type_line.card_types, ["Sorcery"]);
    assert!(face.type_line.supertypes.is_empty());
    assert!(face.type_line.subtypes.is_empty());
    assert_eq!(face.colors, Some(vec!["B".into()]));
    assert_eq!(card.color_identity, Some(vec!["B".into()]));
    assert_eq!(face.oracle_text, ORACLE);
    assert_eq!(
        (
            face.power.as_ref(),
            face.toughness.as_ref(),
            face.loyalty.as_ref(),
            face.defense.as_ref()
        ),
        (None, None, None, None)
    );
    assert!(card.keywords.is_empty());
    assert!(card.components.is_empty());
    assert!(card.deck_restrictions.is_empty());
    assert!(card.casting_restrictions.is_empty());
    let mut source: serde_json::Value = serde_json::from_str(hymn_source()).unwrap();
    source["name"] = "Unrelated Random Discard".into();
    source["oracle_id"] = "00000000-0000-4000-8000-000000000971".into();
    let renamed = oracle_grammar()
        .compile_json_line(&source.to_string(), &ruleset)
        .expect("renamed consumer");
    assert_fixed_discard(&renamed);
    assert_eq!(renamed.abilities[0].spec, canonical.abilities[0].spec);
    assert_eq!(renamed.abilities[0].program, canonical.abilities[0].program);
    for text in [
        "Target player discards two cards.",
        "Target player discards two cards at random. Draw a card.",
        "Each player discards two cards at random.",
        "Target player discards up to two cards at random.",
    ] {
        source["oracle_text"] = text.into();
        if let Ok(near_miss) = oracle_grammar().compile_json_line(&source.to_string(), &ruleset) {
            // A node-lowered ability carries its meaning in its program.
            assert_ne!(
                near_miss
                    .abilities
                    .iter()
                    .map(|a| (&a.spec, &a.program))
                    .collect::<Vec<_>>(),
                canonical
                    .abilities
                    .iter()
                    .map(|a| (&a.spec, &a.program))
                    .collect::<Vec<_>>(),
                "dropped clause: {text}"
            );
        }
    }
}
