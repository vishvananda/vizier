fn grant_captured_land_type_landwalk(
    captures: &[TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    target_capture: usize,
    land_type_capture: usize,
    snow: bool,
) -> Result<(), CharacteristicError> {
    if captured_object(captures, target_capture)? == object {
        let land_type = vizier_content_magic::LandType::from_runtime_tag(
            captured_integer(captures, land_type_capture)?.get(),
        )
        .ok_or(CharacteristicError::InvalidEffectCapture)?;
        let landwalk_types = if snow {
            &mut current.landwalk_snow_land_types
        } else {
            &mut current.landwalk_land_types
        };
        if let Err(index) = landwalk_types.binary_search(&land_type) {
            landwalk_types.insert(index, land_type);
        }
    }
    Ok(())
}

fn set_captured_color(
    captures: &[TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    target_capture: usize,
    color_capture: usize,
) -> Result<(), CharacteristicError> {
    if captured_object(captures, target_capture)? == object {
        current.colors = singleton_color(captured_color(captures, color_capture)?)?;
    }
    Ok(())
}
