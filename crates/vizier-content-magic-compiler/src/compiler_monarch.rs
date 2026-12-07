//! Oracle source-entry monarchy, independent of the source's identity.
use crate::ability_spec::MagicDesignation;
use crate::{AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(EffectPrimitive::AssignExclusiveDesignation {
            designation: MagicDesignation::Monarch,
            recipient: EffectRecipient::AbilityController,
        })
    ) {
        return None;
    }
    let program_kind = match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    Some(vizier_content_magic::monarch_program::acquire(program_kind))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::AssignExclusiveDesignation {
        designation,
        recipient,
    }) = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::players::EFFECT_ASSIGN_EXCLUSIVE_DESIGNATION,
    );
    match designation {
        MagicDesignation::Initiative => {
            hash.tag(crate::semantic_tag::players::INITIATIVE_DESIGNATION);
        }
        MagicDesignation::Monarch => hash.tag(crate::semantic_tag::players::MONARCH_DESIGNATION),
    }
    crate::hash::hash_effect_recipient(hash, *recipient);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn source_entry_monarch_compiles_and_renders() {
        let rules = crate::default_ruleset().unwrap();
        for (kind, subject) in [
            ("Creature", "creature"),
            ("Artifact Creature", "creature"),
            ("Artifact", "artifact"),
            ("Enchantment", "enchantment"),
            ("Land", "land"),
        ] {
            let text = format!("When this {subject} enters, you become the monarch.");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000722", "name":"Generic Monarch Source", "layout":"normal", "type_line":kind, "mana_cost":"{1}", "power":"2", "toughness":"3", "oracle_text":text}).to_string();
            let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
            let ability = &card.abilities[0];
            let trigger = ability
                .spec
                .trigger
                .as_ref()
                .expect("monarch entry trigger");
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
            assert_eq!(
                ability.spec.effects,
                [EffectSpec::Primitive(
                    EffectPrimitive::AssignExclusiveDesignation {
                        designation: MagicDesignation::Monarch,
                        recipient: EffectRecipient::AbilityController,
                    }
                )]
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
