use crate::{AbilityAst, CardCastingRestriction};

pub(super) const fn restriction_for_ast(ast: &AbilityAst) -> Option<CardCastingRestriction> {
    match ast {
        AbilityAst::SpellEffects(spell) => spell.casting_restriction,
        _ => None,
    }
}

pub(super) fn registered_restriction_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![
            SyntaxForm {
                id: "mtg.frame.casting-restriction.canonical",
                mechanic: "casting.restriction",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-card-restrictions.jsonl"],
            },
            SyntaxForm {
                id: "mtg.frame.casting-restriction.named",
                mechanic: "casting.restriction",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-card-restrictions.jsonl"],
            },
        ])
        .expect("casting restriction registrations have fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_restriction_registry())
}
