use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

use super::{
    CharacteristicEffectOperation, CharacteristicError, CurrentCharacteristics, TypedValue,
};

pub fn apply(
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
