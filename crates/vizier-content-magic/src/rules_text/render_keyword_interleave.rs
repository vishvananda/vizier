#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use crate::RulesTextToken;
use crate::{DefinitionCatalog, KeywordAbilityId, RulesTextBlock, RulesTextBlockSource};

pub(super) fn groups(
    catalog: &DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
    source_keywords: &[KeywordAbilityId],
    source_ordinals: &[u32],
    keywords: &[KeywordAbilityId],
) -> Option<Vec<(u32, Vec<KeywordAbilityId>)>> {
    if source_keywords.len() != source_ordinals.len()
        || keywords
            .iter()
            .any(|keyword| !source_keywords.contains(keyword))
    {
        return None;
    }
    let mut groups = BTreeMap::<u32, Vec<KeywordAbilityId>>::new();
    let mut unlocated_nonintrinsic = Vec::new();
    for (keyword, ordinal) in source_keywords.iter().zip(source_ordinals) {
        if !keywords.contains(keyword) {
            continue;
        }
        // Scry is action metadata rendered by its effect/trigger body. It has
        // no standalone keyword clause whose missing position can reorder a list.
        if catalog
            .registries
            .keywords
            .get(*keyword)
            .is_some_and(|entry| entry.external_id == "Scry")
        {
            continue;
        }
        if *ordinal == u32::MAX {
            if super::render_keyword_order::is_intrinsic_keyword(catalog, *keyword) {
                return None;
            }
            unlocated_nonintrinsic.push(*keyword);
            continue;
        }
        groups.entry(*ordinal).or_default().push(*keyword);
    }
    if unlocated_nonintrinsic.iter().any(|keyword| {
        !unlocated_keyword_has_separate_paragraph(catalog, abilities, *keyword, &groups)
    }) && abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .any(|ability| groups.contains_key(&ability.ordinal))
    {
        return None;
    }
    let mut combined: Vec<(u32, Vec<KeywordAbilityId>)> = Vec::new();
    for (ordinal, group) in groups {
        if let Some((previous, keywords)) = combined.last_mut()
            && !keywords.iter().chain(&group).any(|keyword| {
                crate::HexproofFromQuality::ALL.iter().any(|quality| {
                    catalog.registries.keywords.id_for(quality.oracle_name()) == Some(*keyword)
                })
            })
            && !abilities.iter().any(|id| {
                catalog
                    .ability(*id)
                    .is_some_and(|ability| (*previous..=ordinal).contains(&ability.ordinal))
            })
        {
            keywords.extend(group);
        } else {
            combined.push((ordinal, group));
        }
    }
    Some(combined)
}

fn unlocated_keyword_has_separate_paragraph(
    catalog: &DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
    keyword: KeywordAbilityId,
    groups: &BTreeMap<u32, Vec<KeywordAbilityId>>,
) -> bool {
    // Toxic's parameter is already rendered from its typed static program.
    // A separate Toxic paragraph cannot obscure a located mixed keyword line.
    // Retain the legacy fallback when it shares that line with intrinsic keywords.
    if catalog
        .registries
        .keywords
        .get(keyword)
        .is_none_or(|entry| entry.external_id != "Toxic")
    {
        return false;
    }
    let toxic = abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| {
            ability.programs.continuous.iter().any(|id| {
                catalog.program(*id).is_some_and(|program| {
                    matches!(
                        crate::decode_static_operation(program),
                        Ok(crate::StaticOperation::Toxic { .. })
                    )
                })
            })
        })
        .collect::<Vec<_>>();
    !toxic.is_empty()
        && toxic
            .iter()
            .all(|ability| !groups.contains_key(&ability.ordinal))
}

pub(super) fn interleave(
    catalog: &DefinitionCatalog,
    blocks: &mut Vec<RulesTextBlock>,
    prefix_len: usize,
    keyword_blocks: Vec<(u32, RulesTextBlock)>,
) -> bool {
    if prefix_len > blocks.len() || keyword_blocks.is_empty() {
        return false;
    }
    let mut positioned = Vec::with_capacity(blocks.len() - prefix_len + keyword_blocks.len());
    for (sequence, block) in blocks.iter().skip(prefix_len).enumerate() {
        let Some(ordinal) = block_ordinal(catalog, &block.source) else {
            return false;
        };
        positioned.push((ordinal, 1_u8, sequence, block.clone()));
    }
    for (sequence, (ordinal, block)) in keyword_blocks.into_iter().enumerate() {
        positioned.push((ordinal, 0_u8, sequence, block));
    }
    positioned.sort_by_key(|(ordinal, kind, sequence, _)| (*ordinal, *kind, *sequence));
    blocks.truncate(prefix_len);
    let mut positioned = positioned.into_iter().peekable();
    while let Some(first) = positioned.next() {
        let ordinal = first.0;
        let mut same_clause = vec![first];
        while positioned
            .peek()
            .is_some_and(|(next_ordinal, _, _, _)| *next_ordinal == ordinal)
        {
            if let Some(next) = positioned.next() {
                same_clause.push(next);
            }
        }
        if let [(_, 0, _, keyword_block), (_, 1, _, ability_block)] = same_clause.as_slice()
            && let Some(block) =
                merge_keyword_with_ability(catalog, keyword_block.clone(), ability_block.clone())
        {
            blocks.push(block);
        } else {
            if same_clause.iter().any(|(_, _, _, block)| {
                let abilities = match &block.source {
                    RulesTextBlockSource::Ability(id) => std::slice::from_ref(id),
                    RulesTextBlockSource::AbilityGroup(ids) => ids.as_slice(),
                    RulesTextBlockSource::ExactSource(_)
                    | RulesTextBlockSource::SplitDivider(_)
                    | RulesTextBlockSource::CastingRestriction(_)
                    | RulesTextBlockSource::CommanderPermission(_)
                    | RulesTextBlockSource::UnlimitedCopies(_)
                    | RulesTextBlockSource::Gift(_)
                    | RulesTextBlockSource::Kicker(_)
                    | RulesTextBlockSource::Splice(_)
                    | RulesTextBlockSource::Sneak(_)
                    | RulesTextBlockSource::Buyback(_)
                    | RulesTextBlockSource::Disturb(_)
                    | RulesTextBlockSource::ConvertedCast(_)
                    | RulesTextBlockSource::Escape(_)
                    | RulesTextBlockSource::Flashback(_)
                    | RulesTextBlockSource::Harmonize(_)
                    | RulesTextBlockSource::Freerunning(_)
                    | RulesTextBlockSource::Prowl(_)
                    | RulesTextBlockSource::Spectacle(_)
                    | RulesTextBlockSource::Mayhem(_)
                    | RulesTextBlockSource::Suspend(_)
                    | RulesTextBlockSource::Madness(_)
                    | RulesTextBlockSource::Miracle(_)
                    | RulesTextBlockSource::Mutate(_)
                    | RulesTextBlockSource::GraveyardDiscard(_)
                    | RulesTextBlockSource::Prototype(_)
                    | RulesTextBlockSource::IntrinsicKeywords(_)
                    | RulesTextBlockSource::MixedClause { .. } => return false,
                };
                ability_precedes_keywords(catalog, abilities)
            }) {
                same_clause.sort_by_key(|(_, kind, sequence, _)| (1 - *kind, *sequence));
            }
            blocks.extend(same_clause.into_iter().map(|(_, _, _, block)| block));
        }
    }
    true
}

fn merge_keyword_with_ability(
    catalog: &DefinitionCatalog,
    keyword_block: RulesTextBlock,
    ability_block: RulesTextBlock,
) -> Option<RulesTextBlock> {
    let RulesTextBlockSource::IntrinsicKeywords(keywords) = keyword_block.source else {
        return None;
    };
    let abilities = match ability_block.source {
        RulesTextBlockSource::Ability(ability) => vec![ability],
        RulesTextBlockSource::AbilityGroup(abilities) => abilities,
        RulesTextBlockSource::ExactSource(_)
        | RulesTextBlockSource::SplitDivider(_)
        | RulesTextBlockSource::CastingRestriction(_)
        | RulesTextBlockSource::CommanderPermission(_)
        | RulesTextBlockSource::UnlimitedCopies(_)
        | RulesTextBlockSource::Gift(_)
        | RulesTextBlockSource::Kicker(_)
        | RulesTextBlockSource::Splice(_)
        | RulesTextBlockSource::Sneak(_)
        | RulesTextBlockSource::Buyback(_)
        | RulesTextBlockSource::Disturb(_)
        | RulesTextBlockSource::ConvertedCast(_)
        | RulesTextBlockSource::Escape(_)
        | RulesTextBlockSource::Flashback(_)
        | RulesTextBlockSource::Harmonize(_)
        | RulesTextBlockSource::Freerunning(_)
        | RulesTextBlockSource::Prowl(_)
        | RulesTextBlockSource::Spectacle(_)
        | RulesTextBlockSource::Mayhem(_)
        | RulesTextBlockSource::Suspend(_)
        | RulesTextBlockSource::Madness(_)
        | RulesTextBlockSource::Miracle(_)
        | RulesTextBlockSource::Mutate(_)
        | RulesTextBlockSource::GraveyardDiscard(_)
        | RulesTextBlockSource::Prototype(_)
        | RulesTextBlockSource::IntrinsicKeywords(_)
        | RulesTextBlockSource::MixedClause { .. } => return None,
    };
    let prowess = !abilities.is_empty()
        && abilities.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                crate::annihilator_amount(catalog, ability).is_some()
                    || crate::is_myriad_keyword(catalog, ability)
                    || (ability.kind == crate::AbilityKind::Triggered
                        && catalog
                            .registries
                            .mechanics
                            .get(ability.mechanic)
                            .is_some_and(|entry| {
                                matches!(
                                    entry.external_id.as_str(),
                                    "keyword.prowess"
                                        | "keyword.flanking"
                                        | "ward.counter_unless_paid"
                                )
                            }))
            })
        });
    // Triggered keyword abilities can share an intrinsic keyword line.
    // Other triggered and activated paragraphs retain their own sentences.
    if !prowess
        && !abilities.iter().all(|id| {
            catalog
                .ability(*id)
                .is_some_and(|ability| ability.kind == crate::AbilityKind::Static)
        })
    {
        return None;
    }
    let ability_first = ability_precedes_keywords(catalog, &abilities);
    let tokens = if let Some(tokens) = interleave_ward_tokens(
        catalog,
        &abilities,
        &keyword_block.tokens,
        &ability_block.tokens,
    ) {
        tokens
    } else if ability_first {
        let mut tokens = ability_block.tokens;
        tokens.push(RulesTextToken::Text(", ".to_owned()));
        let mut keyword_tokens = keyword_block.tokens;
        lowercase_keyword_terms(&mut keyword_tokens, false);
        tokens.extend(keyword_tokens);
        tokens
    } else {
        let mut ability_tokens = ability_block.tokens;
        lowercase_first_text(&mut ability_tokens);
        let mut tokens = keyword_block.tokens;
        if prowess {
            lowercase_keyword_terms(&mut tokens, true);
            lowercase_keyword_terms(&mut ability_tokens, false);
        }
        tokens.push(RulesTextToken::Text(", ".to_owned()));
        tokens.extend(ability_tokens);
        tokens
    };
    Some(RulesTextBlock {
        source: RulesTextBlockSource::MixedClause {
            keywords,
            abilities,
        },
        tokens,
    })
}

fn interleave_ward_tokens(
    catalog: &DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
    keyword_tokens: &[RulesTextToken],
    ability_tokens: &[RulesTextToken],
) -> Option<Vec<RulesTextToken>> {
    let [id] = abilities else {
        return None;
    };
    let ability = catalog.ability(*id)?;
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)?
        .external_id
        != "ward.counter_unless_paid"
    {
        return None;
    }
    let crate::AbilityOwner::Face(face) = ability.owner else {
        return None;
    };
    let face = catalog.face(face)?;
    let ward = face.keywords.iter().position(|id| {
        catalog
            .registries
            .keywords
            .get(*id)
            .is_some_and(|entry| entry.external_id == "Ward")
    })?;
    let split = keyword_tokens
        .iter()
        .position(|token| {
            if let RulesTextToken::Keyword(id, _) = token {
                face.keywords
                    .iter()
                    .position(|keyword| keyword == id)
                    .is_some_and(|position| position > ward)
            } else {
                false
            }
        })
        .unwrap_or(keyword_tokens.len());
    let mut tokens = keyword_tokens[..split].to_vec();
    if matches!(tokens.last(), Some(RulesTextToken::Text(text)) if text == ", ") {
        tokens.pop();
    }
    let mut ward_tokens = ability_tokens.to_vec();
    if !tokens.is_empty() {
        lowercase_keyword_terms(&mut tokens, true);
        lowercase_first_text(&mut ward_tokens);
        tokens.push(RulesTextToken::Text(", ".to_owned()));
    }
    tokens.extend(ward_tokens);
    if split < keyword_tokens.len() {
        tokens.push(RulesTextToken::Text(", ".to_owned()));
        let mut closing = keyword_tokens[split..].to_vec();
        lowercase_keyword_terms(&mut closing, false);
        tokens.extend(closing);
    }
    Some(tokens)
}

fn lowercase_keyword_terms(tokens: &mut [RulesTextToken], preserve_first: bool) {
    let mut first = true;
    for token in tokens {
        if let RulesTextToken::Keyword(_, case) = token {
            if !preserve_first || !first {
                *case = super::token::TermCase::Lowercase;
            }
            first = false;
        }
    }
}

fn lowercase_first_text(tokens: &mut [RulesTextToken]) {
    if let Some(RulesTextToken::Text(text)) = tokens
        .iter_mut()
        .find(|token| matches!(token, RulesTextToken::Text(text) if !text.is_empty()))
        && let Some(first) = text.chars().next()
        && first.is_ascii_uppercase()
    {
        text.replace_range(..first.len_utf8(), &first.to_ascii_lowercase().to_string());
    }
}

fn block_ordinal(catalog: &DefinitionCatalog, source: &RulesTextBlockSource) -> Option<u32> {
    match source {
        RulesTextBlockSource::Ability(ability) => catalog.ability(*ability).map(|a| a.ordinal),
        RulesTextBlockSource::AbilityGroup(abilities) => abilities
            .iter()
            .map(|ability| {
                catalog
                    .ability(*ability)
                    .map(|definition| definition.ordinal)
            })
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min(),
        RulesTextBlockSource::MixedClause { abilities, .. } => abilities
            .iter()
            .map(|ability| {
                catalog
                    .ability(*ability)
                    .map(|definition| definition.ordinal)
            })
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min(),
        RulesTextBlockSource::Freerunning(face) => catalog.face(*face)?.freerunning_ordinal,
        RulesTextBlockSource::Prowl(face) => catalog.face(*face)?.prowl_ordinal,
        RulesTextBlockSource::Spectacle(face) => catalog.face(*face)?.spectacle_ordinal,
        RulesTextBlockSource::Suspend(face) => catalog
            .face(*face)?
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .find(|ability| {
                catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .is_some_and(|entry| entry.external_id == "casting.suspend")
            })
            .map(|ability| ability.ordinal),
        RulesTextBlockSource::ExactSource(_)
        | RulesTextBlockSource::SplitDivider(_)
        | RulesTextBlockSource::CastingRestriction(_)
        | RulesTextBlockSource::CommanderPermission(_)
        | RulesTextBlockSource::UnlimitedCopies(_)
        | RulesTextBlockSource::Gift(_)
        | RulesTextBlockSource::Kicker(_)
        | RulesTextBlockSource::Splice(_)
        | RulesTextBlockSource::Sneak(_)
        | RulesTextBlockSource::Buyback(_)
        | RulesTextBlockSource::Disturb(_)
        | RulesTextBlockSource::ConvertedCast(_)
        | RulesTextBlockSource::Escape(_)
        | RulesTextBlockSource::Flashback(_)
        | RulesTextBlockSource::Harmonize(_)
        | RulesTextBlockSource::Mayhem(_)
        | RulesTextBlockSource::Madness(_)
        | RulesTextBlockSource::Miracle(_)
        | RulesTextBlockSource::Mutate(_)
        | RulesTextBlockSource::GraveyardDiscard(_)
        | RulesTextBlockSource::Prototype(_)
        | RulesTextBlockSource::IntrinsicKeywords(_) => None,
    }
}

fn ability_precedes_keywords(
    catalog: &DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
) -> bool {
    abilities
        .first()
        .and_then(|id| catalog.ability(*id))
        .and_then(|ability| match ability.owner {
            crate::AbilityOwner::Face(face) => catalog.face(face),
            crate::AbilityOwner::Token(_) => None,
        })
        .is_some_and(|face| {
            super::render_keyword_order::ability_precedes_intrinsic_keywords(
                catalog,
                &face.keywords,
                abilities,
            )
        })
}

/// A typed clause position for a cost block, ability, or intrinsic keyword group.
pub(super) fn face_block_ordinal(
    catalog: &DefinitionCatalog,
    face: &crate::FaceDefinition,
    source: &RulesTextBlockSource,
) -> Option<u32> {
    if let RulesTextBlockSource::IntrinsicKeywords(ids) = source {
        return face
            .keywords
            .iter()
            .zip(&face.keyword_ordinals)
            .filter_map(|(id, ordinal)| ids.contains(id).then_some(*ordinal))
            .min();
    }
    block_ordinal(catalog, source)
}
