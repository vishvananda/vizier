//! Lowering for static library-top permissions.
use crate::StaticRuleEffect;
use vizier_rules::{Program, RestrictionKind};

pub(super) fn lower(rule: &StaticRuleEffect) -> Option<Program> {
    match rule {
        StaticRuleEffect::LibraryTopTypes { look, types } => {
            Some(crate::compiler_effects::constant_restriction_program(
                vec![
                    i64::from(*look),
                    i64::from(
                        types
                            .iter()
                            .fold(0_u32, |bits, t| bits | u32::from(t.runtime_bit())),
                    ),
                ],
                RestrictionKind::PlayLibraryTopTypes,
            ))
        }
        StaticRuleEffect::RevealLibraryTop => {
            Some(crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::RevealLibraryTop,
            ))
        }
        StaticRuleEffect::LookAtLibraryTop => {
            Some(crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::LookAtLibraryTop,
            ))
        }
        StaticRuleEffect::CastLibraryTopSubtype(subtype) => {
            Some(crate::compiler_static::static_subtype_restriction_program(
                subtype,
                RestrictionKind::CastLibraryTopSubtype,
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn arbitrary_subtypes_round_trip_as_typed_permissions() {
        for subtype in ["Dragon", "Elf", "Wizard"] {
            let text = format!(
                "You may look at the top card of your library any time.\nYou may cast {subtype} spells from the top of your library."
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009701",
                "name":"Generic Library Observer", "layout":"normal", "type_line":"Artifact", "mana_cost":"{2}", "oracle_text":text}).to_string();
            let ruleset = default_ruleset().expect("ruleset");
            let compiled = compile_json_line(&source, &ruleset).expect("compile");
            let programs = compiled
                .abilities
                .iter()
                .map(|ability| {
                    vizier_content_magic::decode_static_library_top_permission(&ability.program)
                })
                .collect::<Vec<_>>();
            assert_eq!(
                programs,
                [
                    Ok(vizier_content_magic::StaticLibraryTopPermission::Look),
                    Ok(vizier_content_magic::StaticLibraryTopPermission::CastSubtype(subtype))
                ]
            );
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
            let loaded = crate::load_cardpack(&bytes).expect("decode");
            let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&loaded.catalog).expect("text"), text);
            let linked =
                ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
            build_catalog(vec![compiled], &linked).expect("validated catalog");
        }
    }
}
