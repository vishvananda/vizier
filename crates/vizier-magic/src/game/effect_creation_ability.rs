/// The captured values one granted-ability marker carries: its recipient, the
/// inert zero power and toughness the characteristic layer applies, and the
/// granted ability itself.
pub(super) const GRANTED_ABILITY_CAPTURES: u16 = 2;

pub(super) fn targeted_grant_ability_program(program: &vizier_rules::Program) -> bool {
    matches!(
        program.captures.as_slice(),
        [capture] if vizier_content_magic::continuous_group::grant_recipient(*capture)
    )
}
