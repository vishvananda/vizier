//! Taking the initiative lowers through the shared exclusive-designation effect.
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, MagicDesignation,
};
use vizier_rules::{ActionKind, Capability, Program, ProgramKind};

fn effect() -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::AssignExclusiveDesignation {
        designation: MagicDesignation::Initiative,
        recipient: EffectRecipient::AbilityController,
    })
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if !spec.targets.is_empty() || spec.effects.as_slice() != [effect()] {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let mut program = vizier_content_magic::initiative_program::take();
    program.kind = kind;
    Some(program)
}

/// Adds the programs that a catalog with the initiative needs from the rules.
pub(crate) fn link_rules(
    catalog: &mut vizier_content_magic::CatalogAssembler,
) -> Result<(), vizier_content_magic::CatalogError> {
    if catalog.programs().iter().any(|program| {
        program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::TakeExclusiveDesignation,
            ))
    }) {
        for (owner, program) in [
            (
                "rules:initiative:take",
                vizier_content_magic::initiative_program::take(),
            ),
            (
                "rules:initiative:venture",
                vizier_content_magic::initiative_program::venture(),
            ),
        ] {
            if !catalog
                .programs()
                .iter()
                .any(|existing| existing == &program)
            {
                catalog.begin_owner(owner);
                catalog.next_program_id()?;
                catalog.push_program(program);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "compiler_initiative_tests.rs"]
pub(crate) mod tests;

/// Initiative brings its rules-created dungeon dependency through the ordinary compiler.
pub(crate) fn with_dependencies(
    mut cards: Vec<crate::CompiledCard>,
    rules: &vizier_rules::Ruleset,
    parent: Option<&vizier_content_magic::DefinitionCatalog>,
) -> Result<Vec<crate::CompiledCard>, crate::CatalogCompilationError> {
    let needed = cards.iter().any(|card| {
        card.all_abilities().any(|ability| {
            ability
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(
                    ActionKind::TakeExclusiveDesignation,
                ))
        })
    });
    if needed && !cards.iter().any(is_undercity) && !parent.is_some_and(has_undercity) {
        for source in include_str!("../../../fixtures/cards/undercity.jsonl")
            .lines()
            .filter(|line| !line.is_empty())
        {
            let source = serde_json::from_str(source).expect("bundled Undercity source record");
            cards.push(
                crate::CardCompilerInput::Oracle(source)
                    .compile(rules)
                    .map_err(crate::CatalogCompilationError::Compilation)?,
            );
        }
    }
    Ok(cards)
}

pub(crate) fn required_capabilities(card: &crate::CompiledCard) -> Vec<Capability> {
    if !card.all_abilities().any(|a| {
        a.program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::TakeExclusiveDesignation,
            ))
    }) {
        return Vec::new();
    }
    vizier_content_magic::initiative_program::venture()
        .required_capabilities
        .into_iter()
        .collect()
}

pub(crate) fn is_undercity(card: &crate::CompiledCard) -> bool {
    card.card.dungeon.is_some()
        && card.card.faces[0]
            .type_line
            .subtypes
            .iter()
            .any(|kind| kind == "Undercity")
}

fn has_undercity(parent: &vizier_content_magic::DefinitionCatalog) -> bool {
    parent
        .registries
        .subtypes
        .id_for("Undercity")
        .is_some_and(|subtype| {
            parent
                .dungeons
                .keys()
                .filter_map(|id| parent.card(*id))
                .filter_map(|card| parent.face(card.default_face))
                .any(|face| face.type_line.subtypes.contains(&subtype))
        })
}
