//! Read-only authoring discovery. Provisional objects never leave this query.
use super::{EditorSpell, EditorSpellUnavailable, PositionEditError, SemanticSetup};
use crate::game::editor::{PositionDraft, PositionEdit};
use crate::state::MagicCost as _;
use crate::state::{GameInt, LockedCost, ManaRequirement, ModeId, PaymentRecord, VariableId};
use crate::{PendingTargetGroup, PendingVariable};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorSpellDiscovery {
    Unavailable(EditorSpellUnavailable),
    Choices(EditorSpellChoices),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSpellModes {
    pub minimum: u16,
    pub maximum: u16,
    pub modes: Vec<ModeId>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSpellDivision {
    pub group: u32,
    pub total: GameInt,
    pub allow_empty: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSpellChoices {
    pub modes: Option<EditorSpellModes>,
    /// Authored history is not bounded by the current player's mana pool.
    pub x: Option<PendingVariable>,
    pub needs_modes: bool,
    pub needs_x: bool,
    /// None until X is supplied; zero cost is an available empty payment.
    pub mana_options: Option<Vec<Vec<ManaRequirement>>>,
    /// None until modes and X are valid. An empty list means no targets.
    pub targets: Option<Vec<PendingTargetGroup>>,
    pub division: Option<EditorSpellDivision>,
    /// Exact result of applying this recipe to an isolated draft. None means
    /// the recipe can be committed at this revision, not that a cast is legal.
    pub validation_error: Option<PositionEditError>,
}

impl PositionDraft {
    /// Discover choices for an incomplete spell recipe without editing the
    /// draft, consuming randomness or exposing a provisional object identity.
    ///
    /// # Errors
    /// Refuses stale revisions, unknown identities and oversized/malformed
    /// recipes. Unsupported construction forms return a typed unavailable reason.
    pub fn discover_spell(
        &self,
        revision: u64,
        recipe: &EditorSpell,
    ) -> Result<EditorSpellDiscovery, PositionEditError> {
        if revision != self.revision() {
            return Err(PositionEditError::StaleRevision);
        }
        let mut setup = SemanticSetup::new(self.engine().clone())
            .map_err(|_| PositionEditError::UnsafeBoundary)?;
        super::support::validate(setup.engine(), recipe)?;
        if super::super::stack::boundary(&setup).is_err() {
            return Ok(EditorSpellDiscovery::Unavailable(
                EditorSpellUnavailable::PriorityWindow,
            ));
        }
        if let Some(reason) = super::support::unavailable(setup.engine(), recipe.definition)? {
            return Ok(EditorSpellDiscovery::Unavailable(reason));
        }
        let choices = super::choices(recipe)?;
        let ability = super::support::ability(setup.engine(), recipe.definition)?;
        let mode_choice =
            ability.and_then(vizier_content_magic::AbilityDefinition::announcement_mode_choice);
        let modes = mode_choice.map(|choice| EditorSpellModes {
            minimum: choice.minimum,
            maximum: choice.maximum,
            modes: choice
                .modes
                .iter()
                .map(|mode| ModeId(mode.ordinal))
                .collect(),
        });
        let needs_modes = !crate::game::decision_modes::valid_choice(mode_choice, &recipe.modes);
        let x = x_constraint(setup.engine(), recipe)?;
        let needs_x = match &x {
            Some(range) => recipe.x.is_none_or(|value| !range.contains(value)),
            None => recipe.x.is_some(),
        };
        let mana_options = (!needs_x)
            .then(|| {
                setup
                    .engine()
                    .pack
                    .locked_mana_cost_options_with_variables(recipe.definition, &choices.variables)
            })
            .flatten();
        // This is the same atomic validator used by mutation; no separately
        // maintained authoring approximation decides whether Apply is enabled.
        let validation_error = self
            .clone()
            .apply(revision, &[PositionEdit::ConstructSpell(recipe.clone())])
            .err();
        let mut result = EditorSpellChoices {
            modes,
            x,
            needs_modes,
            needs_x,
            mana_options,
            targets: None,
            division: None,
            validation_error,
        };
        if !needs_modes && !needs_x {
            // Target announcement precedes locked payment. This private query
            // subject has no claimed payment and is never finalized/exported.
            let object = super::stage(
                &mut setup,
                recipe,
                &choices,
                LockedCost::mana(vec![]),
                PaymentRecord { payments: vec![] },
            )?;
            result.targets = Some(super::offers(setup.engine(), object, &choices));
            let contract = setup
                .engine()
                .announced_division_contract(
                    crate::game::in_flight::InFlightSubject::Cast(object),
                    &choices,
                )
                .map_err(|_| PositionEditError::InvalidSpellChoices)?;
            result.division = contract
                .map(|(group, total, allow_empty)| {
                    Ok(EditorSpellDivision {
                        group: u32::try_from(group.0).map_err(|_| PositionEditError::Bounds)?,
                        total: total.into(),
                        allow_empty,
                    })
                })
                .transpose()?;
        }
        Ok(EditorSpellDiscovery::Choices(result))
    }
}

fn x_constraint(
    engine: &crate::MagicEngine,
    recipe: &EditorSpell,
) -> Result<Option<PendingVariable>, PositionEditError> {
    if !engine.pack.has_variable_mana_cost(recipe.definition) {
        return Ok(None);
    }
    let ability = super::support::ability(engine, recipe.definition)?;
    if ability.is_some_and(crate::game::variable::graveyard_defined_x) {
        let values = engine
            .opponent_graveyard_x_values(recipe.controller)
            .map_err(|_| PositionEditError::InvalidSpellChoices)?;
        return Ok(PendingVariable::from_sorted_values(VariableId(0), values));
    }
    Ok(Some(PendingVariable::interval(
        VariableId(0),
        0.into(),
        i64::MAX.into(),
    )))
}
