use vizier_content_magic::{AbilityDefId, GrantedKeyword, KeywordAbilityId};

use super::{
    ContinuousEffectContext, ContinuousEffectMutation, EffectId, EngineFault, MagicEventKind,
    ObjectId, ObjectReference, RulesQuery, captured_int,
};

/// The locked target of one keyword layer part, and whether it grants or removes.
#[derive(Clone, Copy)]
pub(super) struct TargetKeywordLayer {
    pub(super) target: ObjectId,
    pub(super) keyword: vizier_content_magic::KeywordAbilityId,
    pub(super) remove: bool,
}

pub(super) fn printed_keyword(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
    ability: AbilityDefId,
    keyword: GrantedKeyword,
) -> Result<KeywordAbilityId, EngineFault> {
    let catalog = engine.pack.catalog();
    let id = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(EngineFault::Characteristics)?;
    let substitutions = crate::game::text_words::ability_substitutions(engine, source, ability);
    Ok(crate::state::substitute_landwalk_keyword(
        catalog,
        id,
        &substitutions,
    ))
}

pub(super) fn captured_keyword_mutation(
    engine: RulesQuery<'_>,
    effect_id: EffectId,
    context: ContinuousEffectContext<'_>,
    mutation: &ContinuousEffectMutation<'_>,
    keyword_capture: u16,
    remove: bool,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let keyword =
        GrantedKeyword::from_runtime_tag(captured_int(mutation.captures, keyword_capture)?)
            .ok_or(EngineFault::Characteristics)?;
    let keyword = printed_keyword(
        engine,
        context.duration_source,
        mutation.source_ability,
        keyword,
    )?;
    let target = mutation.target.ok_or(EngineFault::Characteristics)?;
    Ok(Some(engine.target_keyword_layer_effect(
        effect_id,
        context.source_object,
        context.controller,
        context.provenance_program,
        TargetKeywordLayer {
            target,
            keyword,
            remove,
        },
    )))
}
