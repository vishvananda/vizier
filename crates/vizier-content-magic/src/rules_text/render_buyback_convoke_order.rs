use super::{RulesTextBlock, RulesTextBlockSource};
use crate::{DefinitionCatalog, FaceDefinition};

pub(super) fn place_after_convoke(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
    blocks: &mut Vec<RulesTextBlock>,
) {
    if face.buyback.is_none() {
        return;
    }
    let Some(convoke) = face.keywords.iter().copied().find(|keyword| {
        catalog
            .registries
            .keywords
            .get(*keyword)
            .is_some_and(|entry| entry.external_id == "Convoke")
    }) else {
        return;
    };
    let Some(buyback_index) = blocks.iter().position(|block| {
        matches!(&block.source, RulesTextBlockSource::Buyback(face_id) if *face_id == face.id)
    }) else {
        return;
    };
    let Some(convoke_index) = blocks.iter().position(|block| {
        matches!(&block.source, RulesTextBlockSource::IntrinsicKeywords(keywords) if keywords.contains(&convoke))
    }) else {
        return;
    };
    move_block_after(blocks, buyback_index, convoke_index);
}

fn move_block_after<T>(blocks: &mut Vec<T>, earlier_index: usize, later_index: usize) {
    if earlier_index >= later_index || later_index >= blocks.len() {
        return;
    }
    let block = blocks.remove(earlier_index);
    blocks.insert(later_index, block);
}
