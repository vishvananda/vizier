/// The captured values one granted-ability marker carries: its recipient, the
/// inert zero power and toughness the characteristic layer applies, and the
/// granted ability itself.
pub(super) const GRANTED_ABILITY_CAPTURES: u16 = 2;

pub(super) fn targeted_grant_ability_program(program: &vizier_rules::Program) -> bool {
    matches!(
        program.captures.as_slice(),
        [capture]
            if capture.tag == 0
                && matches!((capture.kind, capture.value_type),
                    (vizier_rules::CaptureKind::LockedTarget, vizier_rules::ValueType::Target)
                    | (vizier_rules::CaptureKind::SourceAtCreation, vizier_rules::ValueType::Object))
    )
}
