use super::{CardLikeRepresentation, CardSubstrate, ComponentArrangement, CopyState};

impl<O, T> CopyState<O, T> {
    /// Preserve captured copiable values and bind their source and creation anchor.
    /// Visibility, content and local-state validation remain the caller's responsibility.
    ///
    /// # Errors
    /// Propagates a missing binding without changing the source record.
    pub fn try_map_references<R, U, E>(
        &self,
        mut object: impl FnMut(&O) -> Result<R, E>,
        mut timestamp: impl FnMut(&T) -> Result<U, E>,
    ) -> Result<CopyState<R, U>, E> {
        let beneath = self
            .beneath
            .iter()
            .map(|layer| {
                Ok(CopyState {
                    copiable: layer.copiable.clone(),
                    copied_from: object(&layer.copied_from)?,
                    creator: layer.creator.as_ref().map(&mut object).transpose()?,
                    established_at: timestamp(&layer.established_at)?,
                    beneath: Vec::new(),
                    other_face: layer.other_face.clone(),
                    other_face_nonmodal: layer.other_face_nonmodal,
                })
            })
            .collect::<Result<Vec<_>, E>>()?;
        Ok(CopyState {
            copiable: self.copiable.clone(),
            copied_from: object(&self.copied_from)?,
            creator: self.creator.as_ref().map(&mut object).transpose()?,
            established_at: timestamp(&self.established_at)?,
            beneath,
            other_face: self.other_face.clone(),
            other_face_nonmodal: self.other_face_nonmodal,
        })
    }
}

impl<O, C, T, E> CardLikeRepresentation<O, C, T, E> {
    /// Preserve substrate kind, arrangement, face and copy state while rebinding
    /// identities. Repeated references must receive the same caller-owned binding.
    /// This mapper does not authorize physical lineage or invent inventory cards.
    ///
    /// # Errors
    /// Propagates a rejected binding without mutating the input.
    pub fn try_map_references<R, D, U, F, X>(
        &self,
        mut object: impl FnMut(&O) -> Result<R, X>,
        mut component: impl FnMut(&C) -> Result<D, X>,
        mut timestamp: impl FnMut(&T) -> Result<U, X>,
        mut event: impl FnMut(&E) -> Result<F, X>,
    ) -> Result<CardLikeRepresentation<R, D, U, F>, X> {
        let substrate = match &self.substrate {
            CardSubstrate::Opaque { owner } => CardSubstrate::Opaque { owner: *owner },
            CardSubstrate::Components {
                definition,
                components,
                arrangement,
            } => CardSubstrate::Components {
                definition: *definition,
                components: std::sync::Arc::new(
                    components
                        .iter()
                        .map(&mut component)
                        .collect::<Result<_, _>>()?,
                ),
                arrangement: match arrangement {
                    ComponentArrangement::Single { component: value } => {
                        ComponentArrangement::Single {
                            component: component(value)?,
                        }
                    }
                    ComponentArrangement::Merged { top } => ComponentArrangement::Merged {
                        top: component(top)?,
                    },
                    ComponentArrangement::Mutated { parts, mutations } => {
                        ComponentArrangement::Mutated {
                            parts: std::sync::Arc::new(
                                parts
                                    .iter()
                                    .map(|part| {
                                        part.try_map_references(
                                            &mut object as &mut dyn FnMut(&O) -> Result<R, X>,
                                            &mut component as &mut dyn FnMut(&C) -> Result<D, X>,
                                            &mut timestamp as &mut dyn FnMut(&T) -> Result<U, X>,
                                            &mut event as &mut dyn FnMut(&E) -> Result<F, X>,
                                        )
                                    })
                                    .collect::<Result<_, _>>()?,
                            ),
                            mutations: *mutations,
                        }
                    }
                    ComponentArrangement::Melded { result } => {
                        ComponentArrangement::Melded { result: *result }
                    }
                },
            },
            CardSubstrate::Token {
                definition,
                owner,
                created_by,
                creation_colors,
                creation_x,
            } => CardSubstrate::Token {
                definition: *definition,
                owner: *owner,
                created_by: object(created_by)?,
                creation_colors: *creation_colors,
                creation_x: creation_x.clone(),
            },
            CardSubstrate::Virtual {
                definition,
                owner,
                kind,
                created_by,
            } => CardSubstrate::Virtual {
                definition: *definition,
                owner: *owner,
                kind: *kind,
                created_by: event(created_by)?,
            },
        };
        Ok(CardLikeRepresentation {
            substrate,
            face: self.face.clone(),
            copy: self
                .copy
                .as_ref()
                .map(|copy| {
                    copy.try_map_references(&mut object, &mut timestamp)
                        .map(Box::new)
                })
                .transpose()?,
        })
    }
}
