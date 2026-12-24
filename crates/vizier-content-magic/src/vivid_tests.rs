use super::*;

pub(crate) fn vivid_mana_and_draw_programs_verify() {
    for program in [mana(), draw()] {
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}
