//! The copy layers of one object (CR 613.1a, 613.2a, 707.2). The newest layer
//! is the object's copy state, so every reader of copiable values sees it.
//! Older layers stay beneath it, and one shows again when a newer copy effect
//! ends.
use super::{CopyState, Timestamp};

impl CopyState {
    fn layer(&self) -> Self {
        Self {
            copiable: self.copiable.clone(),
            copied_from: self.copied_from.clone(),
            established_at: self.established_at,
            creator: self.creator.clone(),
            beneath: Vec::new(),
            other_face: self.other_face.clone(),
            other_face_nonmodal: self.other_face_nonmodal,
        }
    }

    fn layers(&self) -> Vec<Self> {
        let mut layers = self.beneath.clone();
        layers.push(self.layer());
        layers
    }

    fn stack(mut layers: Vec<Self>) -> Option<Self> {
        let mut top = layers.pop()?;
        top.beneath = layers;
        Some(top)
    }

    /// This newer layer over `current`, for a copy effect that can end.
    pub(crate) fn above(mut self, current: Option<&Self>) -> Self {
        self.beneath = current.map_or_else(Vec::new, Self::layers);
        self
    }

    /// What remains when the copy effects that started at `ended` end.
    pub(crate) fn without(&self, ended: &[Timestamp]) -> Option<Self> {
        let mut layers = self.layers();
        layers.retain(|layer| !ended.contains(&layer.established_at));
        Self::stack(layers)
    }

    /// The oldest layer. It is the identity of a copy of a spell (CR 707.10).
    pub(crate) fn oldest(&self) -> Self {
        self.beneath
            .first()
            .map_or_else(|| self.layer(), Self::clone)
    }
}
