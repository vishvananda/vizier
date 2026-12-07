//! Copied spell text is definition data; the hand object is needed only while announcing it.

use vizier_content_magic::FaceDefId;
use vizier_core::ObjectId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplicedText {
    pub announcement_source: Option<ObjectId>,
    pub face: FaceDefId,
    pub ability_ordinal: u32,
}
