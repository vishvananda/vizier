//! Typed source-specific and spell-card graveyard-to-exile replacements.
use vizier_content_magic::RegionCardType;
use vizier_rules::{
    CONTINUATION_VERSION, IR_VERSION, ObjectPredicate, Operation, Program, ProgramKind, Register,
    ValueType,
};

fn program(parameters: Vec<Register>, rule: Operation) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters,
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![rule, Operation::Return],
    }
}

/// "If this would be put into a graveyard from anywhere, exile it instead."
pub(crate) fn source() -> Program {
    let source = Register::new(0, ValueType::Object);
    program(
        vec![source],
        Operation::EmitGraveyardExile {
            predicate: Some(ObjectPredicate::SameObject(0)),
            inputs: vec![source],
            cards_only: false,
            from_battlefield: false,
            counters: None,
        },
    )
}

/// "If an instant or sorcery card would be put into a graveyard from
/// anywhere, exile it instead."
pub(crate) fn spell_cards() -> Program {
    program(
        Vec::new(),
        Operation::EmitGraveyardExile {
            predicate: Some(ObjectPredicate::CardTypes(
                RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit(),
            )),
            inputs: Vec::new(),
            cards_only: true,
            from_battlefield: false,
            counters: None,
        },
    )
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod tests {
    use vizier_content_magic::{StaticRestriction, decode_static_restriction};

    const DRYAD: &str = r#"{"oracle_id":"b8ca5877-ac9e-4b15-8c23-c70f61b01895","name":"Dryad Militant","layout":"normal","mana_cost":"{G/W}","type_line":"Creature — Dryad Soldier","oracle_text":"({G/W} can be paid with either {G} or {W}.)\nIf an instant or sorcery card would be put into a graveyard from anywhere, exile it instead.","power":"2","toughness":"1","keywords":[]}"#;

    #[test]
    fn printed_dryad_militant_roundtrips_as_a_battlefield_spell_card_replacement() {
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(DRYAD, &rules).expect("printed Dryad Militant");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("Dryad has exactly one ability");
        };
        assert!(matches!(
            decode_static_restriction(&ability.program),
            Ok(StaticRestriction::GraveyardExile(rule))
                if rule.cards_only && !rule.from_battlefield
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("typed evidence");
        let bytes = crate::compile_cardpack_artifact(DRYAD, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("roundtrip");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).expect("typed rules text"),
            "If an instant or sorcery card would be put into a graveyard from anywhere, exile it instead."
        );
    }
}
