use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

use super::{
    CharacteristicEffectOperation, CharacteristicError, CurrentCharacteristics, TypedValue,
};

pub(super) fn apply(
    catalog: &DefinitionCatalog,
    operation: CharacteristicEffectOperation,
    captures: &[TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let (target_capture, supertype_capture, remove) = match operation {
        CharacteristicEffectOperation::GrantSupertype {
            target_capture,
            supertype_capture,
        } => (target_capture, supertype_capture, false),
        CharacteristicEffectOperation::RemoveSupertype {
            target_capture,
            supertype_capture,
        } => (target_capture, supertype_capture, true),
        _ => unreachable!("supertype helper received another operation"),
    };
    if super::captures::captured_object(captures, target_capture)? != object {
        return Ok(());
    }
    let supertype = catalog
        .registries
        .supertypes
        .id_for(super::captures::captured_supertype(captures, supertype_capture)?.oracle_name());
    let Some(supertype) = supertype else {
        // An unregistered type cannot appear on any current characteristic.
        // Removing it is a no-op; granting it still requires a registry ID.
        return if remove {
            Ok(())
        } else {
            Err(CharacteristicError::UnknownEffectSelector)
        };
    };
    if remove {
        if let Ok(index) = current.type_line.supertypes.binary_search(&supertype) {
            current.type_line.supertypes.remove(index);
        }
    } else if let Err(index) = current.type_line.supertypes.binary_search(&supertype) {
        current.type_line.supertypes.insert(index, supertype);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ObjectReference;
    use crate::{CardPack, MagicEngine};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn absent_valid_supertype_removal_is_noop_but_invalid_tags_and_grants_fail() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000cb56","name":"Ordinary Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;
        let pack = CardPack::from_json_lines(source).unwrap();
        assert!(
            pack.catalog()
                .registries
                .supertypes
                .id_for("Snow")
                .is_none()
        );
        let card = pack.id_for_name("Ordinary Forest").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([125; 16]),
            [125; 32],
            pack,
            [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
            1,
        )
        .unwrap();
        let object = engine.state.objects().iter().next().unwrap().0;
        let before = engine.current_characteristics(object).unwrap();
        let capture = |tag: i64| {
            vec![
                TypedValue::Object(ObjectReference::Live(object)),
                TypedValue::Integer(tag.into()),
            ]
        };
        let remove = CharacteristicEffectOperation::RemoveSupertype {
            target_capture: 0,
            supertype_capture: 1,
        };
        let grant = CharacteristicEffectOperation::GrantSupertype {
            target_capture: 0,
            supertype_capture: 1,
        };
        let valid = capture(vizier_content_magic::Supertype::Snow.runtime_tag());
        let invalid = capture(i64::MAX);
        let mut current = before.clone();
        apply(engine.pack.catalog(), remove, &valid, object, &mut current).unwrap();
        assert_eq!(current, before);
        assert!(matches!(
            apply(
                engine.pack.catalog(),
                remove,
                &invalid,
                object,
                &mut current
            ),
            Err(CharacteristicError::InvalidEffectCapture)
        ));
        assert!(matches!(
            apply(engine.pack.catalog(), grant, &valid, object, &mut current),
            Err(CharacteristicError::UnknownEffectSelector)
        ));
        assert!(matches!(
            apply(
                engine.pack.catalog(),
                remove,
                &valid[..1],
                object,
                &mut current
            ),
            Err(CharacteristicError::MissingEffectCapture)
        ));
    }
}
