//! Create defined tokens when the creature enchanted by an Aura changes zones.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, ResolutionNumberExpression,
    TriggerControllerScope, TriggerSubject,
};

pub(crate) fn create(
    dies: bool,
    count: ResolutionNumberExpression,
    token: crate::TokenSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        zone_change_trigger(
            dies.then_some(AbilityZone::Graveyard),
            EffectSpec::CreateToken { count, token },
        ),
        if dies {
            "trigger.attached_creature_dies_defined_token"
        } else {
            "trigger.attached_creature_leaves_defined_token"
        },
        "object.create_token",
    )
}

fn zone_change_trigger(to_zone: Option<AbilityZone>, effect: EffectSpec) -> AbilityAst {
    crate::compiler_triggers::event_ast::zone_change_effect_trigger_ast(
        crate::compiler_triggers::event_ast::ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: vec![PermanentType::Creature],
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObject,
        },
        None,
        effect,
    )
}

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn attached_token_oracle_text_compiles_renders_and_roundtrips_without_identity() {
        let cases = [
            (
                "00000000-0000-4000-8000-00000000fa11",
                "Generic Griffin Aura",
                "Enchant creature\nEnchanted creature gets +2/+2 and has flying.\nWhen enchanted creature dies, create a 2/2 white Griffin creature token with flying.",
            ),
            (
                "00000000-0000-4000-8000-00000000fa12",
                "Generic Soldier Aura",
                "Enchant creature you control\nWhen enchanted creature dies, create X 1/1 white Soldier creature tokens, where X is its power.",
            ),
            (
                "00000000-0000-4000-8000-00000000fa13",
                "Generic Spirit Aura",
                "Enchant creature\nEnchanted creature gets +1/+1.\nWhen enchanted creature leaves the battlefield, create a 1/1 white Spirit creature token with flying.",
            ),
        ];
        for (id, name, oracle_text) in cases {
            let source = serde_json::json!({
                "oracle_id": id,
                "name": name,
                "layout": "normal",
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "keywords": ["Enchant"]
            })
            .to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                    .unwrap_or_else(|failure| {
                        panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
                    });
            assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
            let evidence = crate::draft_evidence(&[compiled]).expect("card evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence)
                .expect("compile cardpack artifact");
            let loaded = crate::load_cardpack(&bytes).expect("load cardpack artifact");
            assert_eq!(
                crate::encode_cardpack(&loaded).expect("encode cardpack"),
                bytes
            );
            crate::catalog_ability_shapes(&loaded.catalog).expect("catalog ability shapes");
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), oracle_text);
            let mut altered = loaded.catalog.clone();
            let id = altered
                .abilities
                .iter()
                .find(|ability| ability.trigger.is_some())
                .unwrap()
                .programs
                .resolution
                .unwrap();
            let program = &mut altered.programs[usize::try_from(id.index()).unwrap()];
            let proposal = program
                .operations
                .iter()
                .position(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::CreateToken,
                            ..
                        }
                    )
                })
                .unwrap();
            let tapped = vizier_rules::Register::new(64, vizier_rules::ValueType::Bool);
            program.operations.insert(
                proposal,
                vizier_rules::Operation::ConstBool {
                    out: tapped,
                    value: true,
                },
            );
            let vizier_rules::Operation::ProposeEvent { inputs, .. } =
                &mut program.operations[proposal + 1]
            else {
                panic!("token creation");
            };
            inputs.push(tapped);
            let report = crate::RulesTextRenderer::new(&altered, crate::ReminderPolicy::None)
                .render_card(altered.cards[0].id);
            assert!(
                !report.is_complete(),
                "must not erase tapped token creation"
            );
            let mut extra = loaded.catalog.clone();
            let program = &mut extra.programs[usize::try_from(id.index()).unwrap()];
            crate::compiler_triggers::render_test_support::append_life_change(program);
            vizier_rules::verify(program, loaded.ruleset.native_registry()).unwrap();
            let report = crate::RulesTextRenderer::new(&extra, crate::ReminderPolicy::None)
                .render_card(extra.cards[0].id);
            assert!(!report.is_complete(), "must not erase another effect");
        }
    }
}
