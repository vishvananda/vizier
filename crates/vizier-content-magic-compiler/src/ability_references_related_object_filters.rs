use crate::{ObjectSetFilter, RelatedObjectSetSelector};

pub(super) fn subtypes(selector: &RelatedObjectSetSelector) -> Vec<&str> {
    selector
        .filters
        .iter()
        .filter_map(|filter| match filter {
            ObjectSetFilter::WithoutSubtype(subtype) => Some(subtype.as_str()),
            ObjectSetFilter::BlockedOnlyByThisCombat { .. }
            | ObjectSetFilter::BlockingThisCombat
            | ObjectSetFilter::WithCardType(_) => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{EffectRecipient, ObjectRelationKind, PermanentType};

    pub(crate) fn exposes_excluded_related_object_subtypes_to_the_catalog() {
        let selector = RelatedObjectSetSelector {
            subject: EffectRecipient::Source,
            relation: ObjectRelationKind::Attachment,
            filters: vec![
                ObjectSetFilter::BlockingThisCombat,
                ObjectSetFilter::WithCardType(PermanentType::Creature),
                ObjectSetFilter::WithoutSubtype("Wall".to_owned()),
            ],
        };
        assert_eq!(subtypes(&selector), ["Wall"]);
    }
}
