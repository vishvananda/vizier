//! The investigate keyword action creates the same defined Clue in every context.
use crate::ability_spec::activated_effects;
use crate::{
    EffectRecipient, EffectSpec, NumberExpr, PermanentType, ResolutionNumberExpression, TokenSpec,
};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(crate) fn clue() -> TokenSpec {
    let mut activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(2)],
        },
        false,
    );
    activation.source_disposition = crate::ActivationSourceDisposition::Sacrifice;
    let draw = activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        })],
        None,
    );
    TokenSpec {
        mana_cost: None,
        entry_mode: crate::TokenEntryMode::Standard,
        transform_into: None,
        name: "Clue Token".to_owned(),
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Artifact],
        subtypes: vec!["Clue".to_owned()],
        power: 0,
        toughness: 0,
        loyalty: None,
        keywords: Vec::new(),
        abilities: vec![draw],
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    }
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(1),
            token,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (token.subtypes == ["Clue"] && token.permanent_types == [PermanentType::Artifact])
        .then_some(())?;
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let one = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![definition, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CreateTokenProposal,
        ]),
        operations: vec![
            Operation::ConstInt { out: one, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, one],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, one],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const REMINDER: &str =
        " (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";

    pub(crate) fn assert_investigate_is_a_defined_clue_with_a_paid_sacrifice_draw() {
        let token = clue();
        assert_eq!(token.permanent_types, [PermanentType::Artifact]);
        assert_eq!(token.subtypes, ["Clue"]);
        let [
            crate::AbilityAst::ActivatedEffects {
                activation,
                effects,
                ..
            },
        ] = token.abilities.as_slice()
        else {
            panic!("Clue activation");
        };
        assert_eq!(
            activation
                .mana_cost
                .as_ref()
                .expect("Clue activation cost")
                .symbols,
            [crate::ManaSymbol::Generic(2)]
        );
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Sacrifice
        );
        assert_eq!(
            effects,
            &[EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })]
        );
    }

    pub(crate) fn assert_investigate_compiles_and_renders_in_activated_spell_and_death_contexts() {
        let texts = [
            ("Artifact", "{3}, {T}: Investigate."),
            ("Instant", "Draw a card. Investigate."),
            (
                "Creature — Human Scout",
                "When this creature dies, investigate.",
            ),
        ];
        let source = texts
            .iter()
            .enumerate()
            .map(|(index, (type_line, text))| {
                serde_json::json!({
                    "oracle_id": format!("00000000-0000-4000-8000-{:012}", index + 990),
                    "name": format!("Generic Investigator {index}"),
                    "layout": "normal",
                    "type_line": type_line,
                    "oracle_text": format!("{text}{REMINDER}"),
                    "keywords": ["Investigate"],
                    "power": if index == 2 { Some("2") } else { None },
                    "toughness": if index == 2 { Some("2") } else { None },
                })
                .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let ruleset = crate::default_ruleset().expect("ruleset");
        let cards = source
            .lines()
            .map(|line| crate::compile_json_line(line, &ruleset).expect("investigate card"))
            .collect::<Vec<_>>();
        for card in &cards {
            assert_eq!(card.tokens.len(), 1);
            assert_eq!(card.tokens[0].abilities.len(), 1);
        }
        let evidence = crate::draft_evidence(&cards).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("pack");
        for (index, (_, text)) in texts.iter().enumerate() {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[index].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            // Node lowering prints the text without its reminder.
            let expected =
                if crate::catalog_builder::display::is_node_lowered(&cards[index].abilities[0]) {
                    (*text).to_owned()
                } else {
                    format!("{text}{REMINDER}")
                };
            assert_eq!(
                report.blocks[0].plain_text(&pack.catalog).expect("text"),
                expected
            );
        }
    }
}
