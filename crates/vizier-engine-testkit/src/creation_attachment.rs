//! Contract for atomic creation followed by a relationship.
use vizier_engine::creation_attachment::{CreationAttachmentHooks, plan};

struct Hooks {
    attachable: bool,
}
impl CreationAttachmentHooks for Hooks {
    type Event = u8;
    type Error = ();
    fn create(&self) -> Result<Vec<u8>, ()> {
        Ok(vec![1])
    }
    fn attach(&self, created: &[u8]) -> Result<Vec<u8>, ()> {
        assert_eq!(created, [1]);
        Ok(if self.attachable { vec![2] } else { vec![] })
    }
}

/// # Panics
/// Panics if creation is lost or attachment is ordered before creation.
pub fn check_creation_precedes_attachment() {
    assert_eq!(plan(&Hooks { attachable: true }), Ok(vec![1, 2]));
    assert_eq!(plan(&Hooks { attachable: false }), Ok(vec![1]));
}
