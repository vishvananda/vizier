//! Manifest moves a chosen card to the battlefield under its controller's
//! face-down 2/2 profile. The origin is typed so library and hand clauses share
//! one action without conflating the choice required for a hand card.
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{ManifestSource, activated_effects, spell_effects};
use crate::{
    AbilityAst, AbilitySpec, AbilityZone, EffectSpec, ResolutionObjectChoiceSpec,
    TargetSpecPredicate, TriggerPlayer,
};

pub(super) fn choice(source: ManifestSource) -> Option<Box<ResolutionObjectChoiceSpec>> {
    (source == ManifestSource::Hand).then(|| {
        Box::new(ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Hand,
                card_types: Vec::new(),
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            },
            source_player: TriggerPlayer::AbilityController,
            chooser: TriggerPlayer::AbilityController,
            minimum: 1,
            maximum: 1,
            reveal: false,
        })
    })
}

pub(crate) fn manifest_spell(
    source: ManifestSource,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Manifest { source, count }],
            None,
        ),
        if source == ManifestSource::Dread {
            "spell.manifest_inspected_library_top"
        } else {
            "spell.manifest_library_top"
        },
        mechanic(source),
    )
}

pub(crate) fn activated(
    mut activation: crate::ActivationSpec,
    source: ManifestSource,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_object_choice = choice(source);
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Manifest { source, count }],
            None,
        ),
        "activated.manifest",
        mechanic(source),
    )
}

pub(crate) fn source_dies(
    source: ManifestSource,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::source_death_trigger_ast(EffectSpec::Manifest { source, count }),
        "trigger.source_dies_manifest",
        mechanic(source),
    )
}

fn mechanic(source: ManifestSource) -> &'static str {
    if source == ManifestSource::Dread {
        "manifest-dread"
    } else {
        "manifest"
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Manifest { source, count }] = spec.effects.as_slice() else {
        return None;
    };
    if *count == 0 || *count > 32 {
        return None;
    }
    if *source == ManifestSource::Dread {
        return (*count == 1).then(|| crate::compiler_manifest_dread::lower(spec));
    }
    lower_cards(spec, *source, *count, ActionKind::ManifestCards)
}

pub(super) fn lower_cards(
    spec: &AbilitySpec,
    source: ManifestSource,
    count: u16,
    action: ActionKind,
) -> Option<Program> {
    (count > 0 && count <= 32 && source != ManifestSource::Dread).then_some(())?;
    let controller = Register::new(0, ValueType::Player);
    let cards = Register::new(1, ValueType::ObjectSet);
    let mut operations = Vec::new();
    let parameters = match source {
        ManifestSource::Hand => {
            (spec.resolution_object_choice.is_some() && count == 1).then_some(())?;
            vec![controller, cards]
        }
        ManifestSource::Dread => unreachable!("lowered by the dread owner"),
        ManifestSource::LibraryTop => {
            let library = Register::new(2, ValueType::Region);
            let amount = Register::new(3, ValueType::Int);
            operations.extend([
                Operation::ResolveRegion {
                    out: library,
                    kind: RegionKind::Library,
                    owner: Some(controller),
                },
                Operation::ConstInt {
                    out: amount,
                    value: i64::from(count),
                },
                Operation::Select {
                    out: cards,
                    selector: SelectorKind::TopObjectsInRegion,
                    inputs: vec![library, amount],
                    maximum: count,
                },
            ]);
            vec![controller]
        }
    };
    operations.extend([
        Operation::ApplyAction {
            kind: action,
            inputs: vec![cards, controller],
            continuation_slot: None,
            item_bound: count,
        },
        Operation::Return,
    ]);
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(action), Capability::ZoneMoveProposal]);
    if source == ManifestSource::LibraryTop {
        required_capabilities.extend([Capability::CandidateSelection, Capability::RegionQuery]);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Manifest { source, count } = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_MANIFEST);
    hash.tag(match source {
        ManifestSource::LibraryTop => 0,
        ManifestSource::Hand => 1,
        ManifestSource::Dread => 2,
    });
    hash.u32(u32::from(*count));
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn assert_manifest_regressions() {
        crate::compiler_manifest_dread::tests::manifest_dread_forms_lower_render_and_round_trip_without_identity_dispatch();
        crate::compiler_manifest_dread::tests::manifest_dread_refuses_nearby_unsupported_meanings();
        crate::compiler_manifest_dread::tests::manifest_dread_artifact_preserves_its_tag_and_implicit_creature_vocabulary();
        manifest_oracle_variants_lower_and_render();
        manifest_oracle_reminders_render();
    }

    fn manifest_oracle_variants_lower_and_render() {
        use crate::{ReminderPolicy, RulesTextRenderer};
        use crate::{build_catalog, compile_oracle_fixture, default_ruleset, ruleset_for_cards};
        let base = default_ruleset().expect("ruleset");
        for (name, type_line, text, expected_source, expected_count) in [
            (
                "Generic Manifest Spell",
                "Sorcery",
                "Manifest the top card of your library.",
                ManifestSource::LibraryTop,
                1,
            ),
            (
                "Generic Manifest Pair",
                "Instant",
                "Manifest the top two cards of your library.",
                ManifestSource::LibraryTop,
                2,
            ),
            (
                "Generic Manifest Engine",
                "Artifact",
                "{T}: Manifest a card from your hand.",
                ManifestSource::Hand,
                1,
            ),
            (
                "Generic Manifest Witness",
                "Creature — Zombie",
                "When this creature dies, manifest the top card of your library.",
                ManifestSource::LibraryTop,
                1,
            ),
        ] {
            let stats = if type_line.starts_with("Creature") {
                r#", "power":"1", "toughness":"1""#
            } else {
                ""
            };
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000601","name":"{name}","layout":"normal","mana_cost":"{{3}}","type_line":"{type_line}","oracle_text":"{text}"{stats}}}"#
            );
            let compiled = compile_oracle_fixture(&source, &base).expect("manifest compiles");
            let ability = compiled.abilities.first().expect("manifest ability");
            assert_eq!(ability.mechanic_id, "manifest");
            assert!(
                matches!(ability.spec.effects.as_slice(), [EffectSpec::Manifest { source, count }]
                    if *source == expected_source && *count == expected_count)
            );
            assert_eq!(
                ability.spec.resolution_object_choice.is_some(),
                expected_source == ManifestSource::Hand,
            );
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("text"), text);
        }
    }

    fn manifest_oracle_reminders_render() {
        use crate::{ReminderPolicy, RulesTextRenderer};

        let base = crate::default_ruleset().expect("ruleset");
        for (name, type_line, text) in [
            (
                "Scroll of Fate",
                "Artifact",
                "{T}: Manifest a card from your hand. (Put that card onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)",
            ),
            (
                "Soul Summons",
                "Sorcery",
                "Manifest the top card of your library. (Put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)",
            ),
            (
                "Ethereal Ambush",
                "Instant",
                "Manifest the top two cards of your library. (To manifest a card, put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)",
            ),
            (
                "Sultai Emissary",
                "Creature — Zombie Warrior",
                "When this creature dies, manifest the top card of your library. (Put that card onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)",
            ),
        ] {
            let stats = if type_line.starts_with("Creature") {
                r#", "power":"1", "toughness":"1""#
            } else {
                ""
            };
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000602","name":"{name}","layout":"normal","mana_cost":"{{3}}","type_line":"{type_line}","oracle_text":{}{stats},"keywords":["Manifest"]}}"#,
                serde_json::to_string(text).expect("oracle text JSON")
            );
            let compiled =
                crate::compile_oracle_fixture(&source, &base).expect("manifest compiles");
            let ruleset =
                crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
            let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("text"), text, "{name}");
        }
    }
}
