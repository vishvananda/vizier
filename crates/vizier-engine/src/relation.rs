//! Historical relationships over game-owned kinds and endpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationSnapshot<K, E> {
    pub kind: K,
    pub from: E,
    pub to: E,
}

impl<K: Clone, E> RelationSnapshot<K, E> {
    /// Rebind both endpoints without replacing a historical relation with a
    /// currently effective fact. Games own visibility and graph admission.
    ///
    /// # Errors
    /// Propagates either binding failure without mutating the original record.
    pub fn try_map_endpoints<T, Error>(
        &self,
        mut endpoint: impl FnMut(&E) -> Result<T, Error>,
    ) -> Result<RelationSnapshot<K, T>, Error> {
        Ok(RelationSnapshot {
            kind: self.kind.clone(),
            from: endpoint(&self.from)?,
            to: endpoint(&self.to)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::RelationSnapshot;
    #[test]
    fn mapping_preserves_kind_and_endpoint_direction() {
        let relation = RelationSnapshot {
            kind: "creator",
            from: 9,
            to: 3,
        };
        let mapped = relation
            .try_map_endpoints(|id| Ok::<_, ()>(format!("bound-{id}")))
            .unwrap();
        assert_eq!(mapped.kind, "creator");
        assert_eq!(mapped.from, "bound-9");
        assert_eq!(mapped.to, "bound-3");
    }
    #[test]
    fn either_unbound_endpoint_refuses_without_changing_history() {
        let relation = RelationSnapshot {
            kind: "creator",
            from: 9,
            to: 3,
        };
        for missing in [9, 3] {
            assert_eq!(
                relation.try_map_endpoints(|id| if *id == missing {
                    Err(missing)
                } else {
                    Ok(*id)
                }),
                Err(missing)
            );
            assert_eq!(relation.from, 9);
            assert_eq!(relation.to, 3);
        }
    }
}
