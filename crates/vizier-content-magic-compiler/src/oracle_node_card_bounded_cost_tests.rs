use super::*;
use oracle_ir_grammar::display::{AstPath, DisplayRole, PathStep};
use oracle_ir_grammar::engine::CardReading;
use oracle_ir_grammar::model::value::to_value;

const ORACLE: &str = "As an additional cost to cast this spell, blight X. X can't be greater than the greatest toughness among creatures you control. (Put X -1/-1 counters on a creature you control.)\nSoul Immolation deals X damage to each opponent and each creature they control.";
const LIMIT: &str = "X can't be greater than the greatest toughness among creatures you control.";
const NO_REMINDER: &str = "As an additional cost to cast this spell, blight X. X can't be greater than the greatest toughness among creatures you control.\nSoul Immolation deals X damage to each opponent and each creature they control.";

fn source() -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "id": "234b70df-8c34-4da7-946e-b8b55a8df390",
        "oracle_id": "338747e8-bed8-4e60-8b19-5c2b80799477",
        "name": "Soul Immolation", "layout": "normal", "mana_cost": "{3}{R}{R}",
        "type_line": "Sorcery", "oracle_text": ORACLE, "keywords": [],
        "colors": ["R"], "color_identity": ["R"],
        "games": ["paper", "arena", "mtgo"], "set": "ecl", "collector_number": "156",
        "scryfall_uri": "https://scryfall.com/card/ecl/156/soul-immolation?utm_source=api"
    }))
    .unwrap()
}

#[test]
fn soul_immolation_pinned_reading_and_attribution() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let faces = super::super::source_faces(&source(), crate::Layout::Normal).unwrap();
    let face = &faces[0];
    let reading = grammar.read(face).unwrap();
    let expected: oracle_ir_grammar::model::ir::Card =
        serde_json::from_str(EXPECTED_READING).unwrap();
    assert_eq!(
        to_value(&reading.card).unwrap(),
        to_value(&expected).unwrap()
    );
    assert!(reading.notes.is_empty());
    let (characteristics, printed) = face.context.as_ref().unwrap();
    let context = grammar
        .0
        .card_input_context(&face.name, &face.text, characteristics, printed.clone())
        .unwrap();
    let selected = CardReading {
        abilities: to_value(&reading.card.abilities).unwrap(),
        notes: reading.notes.clone(),
    };
    let template = grammar
        .0
        .display_source(&face.name, &face.text, &context, &selected)
        .unwrap();
    assert_eq!(template.format_version, 1);
    assert_eq!(template.schema_version, 248);
    assert_eq!(template.grammar, "2ac09b961a71585f");
    assert_eq!(template.text, ORACLE);
    let paths = [
        (AstPath(vec![PathStep::Index(0)]), 0..177),
        (AstPath(vec![PathStep::Index(1)]), 0..177),
        (
            AstPath(vec![
                PathStep::Index(1),
                PathStep::Variant("WithPresentation".into()),
                PathStep::Field("ability".into()),
            ]),
            52..127,
        ),
        (AstPath(vec![PathStep::Index(2)]), 178..257),
    ];
    for (path, range) in paths {
        assert!(
            template
                .nodes
                .iter()
                .any(|node| node.path == path && node.bytes == range)
        );
    }
    assert!(
        template
            .spans
            .iter()
            .any(|span| matches!(span.role, DisplayRole::Reminder) && span.bytes == (128..177))
    );
    let (displays, ranges) = display::attribute_with_ranges(&grammar.0, face, &reading, 3).unwrap();
    assert_eq!(ranges, [Some(0..177), Some(0..177), Some(178..257)]);
    assert_eq!(displays[0], displays[1]);
    assert_eq!(
        display::plain_text(&displays[0], &face.name),
        NO_REMINDER.split('\n').next().unwrap()
    );
}

#[test]
fn shared_cost_declarations_require_identical_attribution_and_full_consumption() {
    use crate::oracle_node::{GroupKind, NodeDeclaration, NodeGroup};
    let declaration = |value| {
        NodeAbility::Group(Box::new(NodeGroup {
            kind: GroupKind::Cast,
            keyword: "",
            listed: false,
            declaration: Some(value),
            parts: Vec::new(),
            catalog: None,
        }))
    };
    let line = NO_REMINDER.split('\n').next().unwrap();
    let bind = |ranges: &[Option<std::ops::Range<usize>>], printed: &str, second: &str| {
        let nodes = vec![
            declaration(NodeDeclaration::AdditionalCosts(vec![
                crate::AdditionalCostSpec::Extension(crate::AdditionalCostExtension::BlightX),
            ])),
            declaration(NodeDeclaration::Maximum(
                crate::VariableMaximum::GreatestControlledToughness,
            )),
        ];
        let display = |text: &str| SourceDisplay {
            tokens: vec![SourceToken::Fixed(RulesTextToken::Text(text.to_owned()))],
        };
        printed_lines_with_ranges(
            nodes,
            vec![display(line), display(second)],
            vec![printed.to_owned()],
            "Probe",
            &[false, false],
            ranges,
        )
    };
    let bound = bind(&[Some(0..177), Some(0..177)], line, line).unwrap();
    assert_eq!(bound[0].line, bound[1].line);
    assert_eq!(bound[0].source, bound[1].source);
    assert!(bind(&[Some(0..177), None], line, line).is_err());
    assert!(bind(&[Some(0..177), Some(52..127)], line, line).is_err());
    assert!(bind(&[Some(0..177), Some(0..177)], line, LIMIT).is_err());
    assert!(
        bind(
            &[Some(0..177), Some(0..177)],
            &format!("{line} Extra."),
            line
        )
        .is_err()
    );
}

#[test]
fn shared_cost_evidence_requires_both_consumed_lines() {
    let head = "As an additional cost to cast this spell, blight X. X can't be greater than the greatest toughness among creatures you control.";
    let spell = "Spell deals X damage.";
    let padded = format!("{head}     \n{spell}");
    assert_eq!(
        shared_cost_variable_clause((9, &padded), head, spell),
        Some((9, head))
    );
    assert!(shared_cost_variable_clause((0, &padded), "other", spell).is_none());
    assert!(shared_cost_variable_clause((0, &padded), head, "other").is_none());
    assert!(shared_cost_variable_clause((0, head), head, spell).is_none());
    assert!(
        shared_cost_variable_clause((0, &format!("{head}\n{spell}\nExtra.")), head, spell)
            .is_none()
    );
}

#[test]
fn soul_immolation_compiles_and_renders_one_shared_line() {
    use crate::{
        AbilityContextSubject, AbilityKind, AdditionalCostExtension, AdditionalCostSpec,
        VariableMaximum,
    };
    let source = source();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 1);
    let spell = &card.abilities[0];
    assert_eq!(spell.spec.kind, AbilityKind::Spell);
    assert_eq!(
        spell.spec.additional_costs,
        [AdditionalCostSpec::Extension(
            AdditionalCostExtension::BlightX
        )]
    );
    assert_eq!(
        spell.spec.variable_maximum,
        Some(VariableMaximum::GreatestControlledToughness)
    );
    assert!(spell.spec.targets.is_empty());
    assert_eq!(spell.source, NO_REMINDER);
    assert_eq!(spell.context_syntax.len(), 1);
    let origin = spell.context_syntax[0].value();
    assert_eq!(
        origin.subject,
        AbilityContextSubject::VariableMaximum(VariableMaximum::GreatestControlledToughness)
    );
    assert_eq!(origin.clause, LIMIT);
    assert_eq!(origin.clause_index, 0);
    assert_eq!(&ORACLE[origin.source_start..][..LIMIT.len()], LIMIT);
    assert!(
        spell
            .program
            .parameters
            .iter()
            .any(|p| p.value_type == vizier_rules::ValueType::Int)
    );
    assert!(
        spell
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::DamageProposal)
    );
    assert_eq!(rules.verify(&spell.program).unwrap(), spell.verification);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), NO_REMINDER);
    let sidecar = crate::OracleTextSidecar::new(
        "2026-08-22",
        [(catalog.cards[0].oracle_id.clone(), ORACLE.to_owned())],
    )
    .unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Source)
        .with_source(&sidecar)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let printed = rendered.plain_text(&catalog).unwrap();
    assert_eq!(printed, ORACLE);
    assert_eq!(
        printed
            .matches("(Put X -1/-1 counters on a creature you control.)")
            .count(),
        1
    );
}

#[test]
fn changed_bound_or_extra_text_never_reuses_the_same_spell() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let canonical = grammar.compile(&source(), &rules).unwrap();
    for text in [
        ORACLE.replace("creatures you control", "creatures your opponents control"),
        ORACLE.replace("greatest toughness", "greatest power"),
    ] {
        let mut changed = source();
        changed.oracle_text = Some(text);
        if let Ok(result) = grammar.compile(&changed, &rules) {
            assert!(
                result
                    .abilities
                    .iter()
                    .all(|ability| ability.spec.variable_maximum
                        != Some(crate::VariableMaximum::GreatestControlledToughness))
            );
        }
    }
    for text in [
        ORACLE.replace(&format!(" {LIMIT}"), ""),
        ORACLE.replace(LIMIT, &format!("{LIMIT} Draw a card.")),
    ] {
        let mut changed = source();
        changed.oracle_text = Some(text);
        if let Ok(result) = grammar.compile(&changed, &rules) {
            assert_ne!(
                result
                    .abilities
                    .iter()
                    .map(|a| (&a.spec, &a.program))
                    .collect::<Vec<_>>(),
                canonical
                    .abilities
                    .iter()
                    .map(|a| (&a.spec, &a.program))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn renamed_printing_preserves_the_typed_spell() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let original = grammar.compile(&source(), &rules).unwrap();
    let mut changed = source();
    changed.name = "Another Sorcery".to_owned();
    changed.oracle_id = "00000000-0000-4000-8000-000000000411".to_owned();
    changed.oracle_text = Some(ORACLE.replace("Soul Immolation", "Another Sorcery"));
    let renamed = grammar.compile(&changed, &rules).unwrap();
    assert_eq!(renamed.abilities.len(), original.abilities.len());
    assert_eq!(renamed.abilities[0].spec, original.abilities[0].spec);
    assert_eq!(renamed.abilities[0].program, original.abilities[0].program);
}

const EXPECTED_READING: &str = r#"{"abilities":[{"args":{"AdditionalCost":{"cost":{"parts":[{"Keyword":{"action":"Blight","amount":{"kind":"AnnouncedX"}}}]},"optional":false,"repetition":"Once"}},"kind":"Casting"},{"args":{"ability":{"args":{"Require":{"args":{"left":{"kind":"AnnouncedX"},"test":{"args":{"comparison":"LessOrEqual","value":{"args":{"aggregation":"Maximum","objects":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"property":"Toughness"},"kind":"Aggregate"}},"kind":"Compare"}},"kind":"Compare"}},"kind":"Casting"},"label":null,"reminder":true},"kind":"WithPresentation"},{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"additional":[],"amount":{"kind":"AnnouncedX"},"preventable":true,"recipients":{"args":[{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"Players"},{"args":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"Objects"}],"kind":"Union"},"rider":null,"source":{"kind":"Source"}},"kind":"DealDamage"},"result":4294967295},"kind":"Effect"}]}},"kind":"Spell"}],"characteristics":{"card_types":["Sorcery"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":3},{"Color":"Red"},{"Color":"Red"}],"power_toughness":null,"subtypes":[],"supertypes":[]},"name":"Soul Immolation","schema_version":248}"#;
