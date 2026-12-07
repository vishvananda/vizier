use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityVocabulary, GrantedAbility,
    NormalizationVocabulary, SpellParts, StaticParts,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Vocabulary;
impl AbilityVocabulary for Vocabulary {
    type Activation = Vec<u16>;
    type AdditionalCost = u16;
    type Target = u16;
    type ModeChoice = u16;
    type Effect = String;
    type Duration = u16;
    type Trigger = u16;
    type Zone = u16;
    type Spell = SpellParts<Self>;
    type Condition = u16;
    type Selector = u16;
}
impl NormalizationVocabulary for Vocabulary {
    fn activation_zones(value: &Vec<u16>) -> Vec<u16> {
        value.clone()
    }
    fn spell_parts(spell: &SpellParts<Self>) -> SpellParts<Self> {
        spell.clone()
    }
    fn grant_parts(grant: &GrantedAbility<'_, Self>) -> StaticParts<Self> {
        assert_eq!(grant.condition, &Some(8));
        assert_eq!(*grant.selector, 9);
        assert_eq!(grant.syntax, "fixture.grant");
        assert_eq!(grant.mechanic, "fixture.action");
        assert!(matches!(grant.granted, AbilityAst::ActivatedEffects { .. }));
        StaticParts {
            active_zones: vec![11],
            effects: vec![format!("grant:{}", grant.ordinal)],
            duration: Some(12),
        }
    }
}
fn activated() -> AbilityAst<Vocabulary> {
    AbilityAst::ActivatedEffects {
        activation: vec![7, 3],
        additional_costs: vec![9, 8],
        targets: vec![4, 1],
        mode_choice: Some(5),
        effects: vec!["first".to_owned(), "second".to_owned()],
        duration: Some(6),
    }
}
#[test]
fn activation_metadata_and_order_survive_independent_normalization() {
    let ast = activated();
    let mut spec = AbilitySpec::from_ast(&ast);
    assert_eq!(
        spec,
        AbilitySpec {
            kind: AbilityKind::Activated,
            active_zones: vec![7, 3],
            activation: Some(vec![7, 3]),
            additional_costs: vec![9, 8],
            targets: vec![4, 1],
            mode_choice: Some(5),
            trigger: None,
            effects: vec!["first".to_owned(), "second".to_owned()],
            duration: Some(6),
        }
    );
    spec.effects.clear();
    assert_eq!(AbilitySpec::from_ast(&ast).effects.len(), 2);
}
#[test]
fn triggered_and_static_explicit_zones_are_not_replaced_by_defaults() {
    let ast = AbilityAst::<Vocabulary>::TriggeredEffects {
        trigger: Box::new(42),
        active_zones: Vec::new(),
        targets: vec![4, 1],
        mode_choice: Some(5),
        effects: vec!["observed".to_owned()],
        duration: Some(6),
    };
    assert_eq!(
        AbilitySpec::from_ast(&ast),
        AbilitySpec {
            kind: AbilityKind::Triggered,
            active_zones: Vec::new(),
            activation: None,
            additional_costs: Vec::new(),
            targets: vec![4, 1],
            mode_choice: Some(5),
            trigger: Some(42),
            effects: vec!["observed".to_owned()],
            duration: Some(6),
        }
    );
    let ast = AbilityAst::<Vocabulary>::StaticEffects {
        active_zones: vec![2, 1],
        effects: vec!["static".to_owned()],
        duration: None,
    };
    let spec = AbilitySpec::from_ast(&ast);
    assert_eq!(spec.kind, AbilityKind::Static);
    assert_eq!(spec.active_zones, vec![2, 1]);
    assert_eq!(spec.duration, None);
    assert!(spec.activation.is_none() && spec.trigger.is_none());
}
#[test]
fn spell_policy_retains_its_costs_targets_modes_and_duration() {
    let parts = SpellParts::<Vocabulary> {
        active_zones: vec![5],
        additional_costs: vec![9],
        targets: vec![4],
        mode_choice: Some(2),
        effects: vec!["one".to_owned(), "two".to_owned()],
        duration: Some(8),
    };
    let spec = AbilitySpec::from_ast(&AbilityAst::<Vocabulary>::SpellEffects(parts.clone()));
    assert_eq!(
        spec,
        AbilitySpec {
            kind: AbilityKind::Spell,
            active_zones: parts.active_zones,
            activation: None,
            additional_costs: parts.additional_costs,
            targets: parts.targets,
            mode_choice: parts.mode_choice,
            trigger: None,
            effects: parts.effects,
            duration: parts.duration,
        }
    );
}
#[test]
fn a_grant_passes_its_complete_descriptor_to_the_game() {
    let ast = AbilityAst::<Vocabulary>::StaticGrantAbility {
        condition: Some(8),
        selector: 9,
        granted: Box::new(activated()),
        granted_syntax: "fixture.grant",
        granted_mechanic: "fixture.action",
        granted_ability_ordinal: 13,
    };
    assert_eq!(
        AbilitySpec::from_ast(&ast),
        AbilitySpec {
            kind: AbilityKind::Static,
            active_zones: vec![11],
            activation: None,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            trigger: None,
            effects: vec!["grant:13".to_owned()],
            duration: Some(12),
        }
    );
}
