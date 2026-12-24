//! The source's current power is compared only when blockers are declared.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn relative_power_compiles_roundtrips_and_renders_from_ir() {
        let clause = "Creatures with power less than this creature's power can't block it.";
        let ruleset = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f721",
            "name": "Generic Relative Power Attacker", "layout": "normal",
            "mana_cost": "{2}", "type_line": "Creature", "oracle_text": clause,
            "power": "3", "toughness": "4"
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
        assert!(pack.catalog.programs.iter().any(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::EmitProhibition {
                        act: vizier_rules::ProhibitedAct::BlockAffected,
                        ..
                    }
                )
            })
        }));
        assert_eq!(
            vizier_rules::RestrictionKind::CantBeBlockedByLowerPower.tag(),
            122
        );
        assert_eq!(
            vizier_rules::RestrictionKind::from_tag(122),
            Some(vizier_rules::RestrictionKind::CantBeBlockedByLowerPower)
        );
        assert!(vizier_rules::RestrictionKind::from_tag(u8::MAX).is_none());
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), clause);
    }
}
