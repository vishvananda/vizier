//! Ability-builder template documents and their canonical text renderer.
//!
//! Templates are writing aids. Rendering produces ordinary rules text, which
//! the pinned compiler alone admits or refuses.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema: u32,
    /// The game whose compiler measures the document, such as `mtg`.
    pub game: String,
    /// Probe cards on which templates are measured, with their self-references.
    pub contexts: Vec<Context>,
    /// Shared slot domains referenced by slot `kind`.
    pub domains: BTreeMap<String, Vec<Choice>>,
    pub triggers: Vec<Template>,
    pub actions: Vec<Template>,
    pub continuous: Vec<Template>,
    /// Composable activation costs, printed in Oracle order by kind.
    pub cost_parts: Vec<CostPart>,
    /// The cost used while measuring actions and restrictions.
    pub default_cost: String,
    pub restrictions: Vec<Choice>,
    pub keywords: Vec<Choice>,
    /// Filled by the exporter; ignored on input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measurement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub id: String,
    pub label: String,
    /// Card types this context stands for, matched by the builder.
    pub types: Vec<String>,
    /// Game-specific probe card fields; the template text is added as rules.
    pub card: serde_json::Value,
    /// Replaces `{self}`; absent where the card refers to itself by name.
    #[serde(default)]
    pub self_noun: Option<String>,
    /// Replaces `{source}`, the subject of a damage sentence. `{name}` is the card name.
    pub source: String,
    /// `{source}` inside a triggered ability, where Oracle refers back with "it".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_source: Option<String>,
    /// Shapes this context admits.
    pub shapes: Vec<Shape>,
    /// Shapes whose rules the game places in a shared scope rather than the front.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<Shape>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Triggered,
    Activated,
    Continuous,
    Spell,
    Keyword,
}
impl Shape {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Triggered => "triggered",
            Self::Activated => "activated",
            Self::Continuous => "continuous",
            Self::Spell => "spell",
            Self::Keyword => "keyword",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub label: String,
    /// Printed form when it differs from `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
impl Choice {
    #[must_use]
    pub fn printed(&self) -> &str {
        self.text.as_deref().unwrap_or(&self.value)
    }
}

/// How a cost part prints. Symbols and generic amounts form one mana group,
/// followed by tap, life and other costs, each separated by a comma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CostKind {
    Generic,
    Symbol,
    Tap,
    Life,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostPart {
    pub id: String,
    pub label: String,
    pub kind: CostKind,
    pub values: Vec<Choice>,
}

/// One chosen cost value; symbols may repeat.
#[derive(Debug, Clone, Copy)]
pub struct CostChoice<'a> {
    pub part: &'a CostPart,
    pub choice: &'a Choice,
    pub count: u8,
}

/// Prints a composite cost: `{2}{R}{R}, {T}, Pay 2 life, Sacrifice a creature`.
#[must_use]
pub fn render_cost(choices: &[CostChoice<'_>]) -> String {
    let mut sorted = choices.to_vec();
    sorted.sort_by_key(|choice| choice.part.kind);
    let mut mana = String::new();
    let mut parts = Vec::new();
    for choice in sorted {
        let text = choice.choice.printed();
        match choice.part.kind {
            CostKind::Generic | CostKind::Symbol => {
                for _ in 0..choice.count.max(1) {
                    mana.push_str(text);
                }
            }
            CostKind::Tap | CostKind::Life | CostKind::Other => parts.push(text.to_owned()),
        }
    }
    if !mana.is_empty() {
        parts.insert(0, mana);
    }
    parts.join(", ")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub label: String,
    /// Rules text with `{slot}`, `{slot:lower}`, `{self}`, `{source}` and `{name}`.
    pub text: String,
    #[serde(default)]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub name: String,
    pub label: String,
    /// A shared domain name, or `values` for a slot-local domain.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Choice>,
    pub default: String,
}

/// One plan step: a template and its chosen slot values.
#[derive(Debug, Clone)]
pub struct Step<'a> {
    pub template: &'a Template,
    pub values: BTreeMap<String, String>,
}

/// One ability assembled from menus.
#[derive(Debug, Clone)]
pub enum Plan<'a> {
    Triggered {
        trigger: Step<'a>,
        actions: Vec<Step<'a>>,
    },
    Activated {
        cost: &'a str,
        actions: Vec<Step<'a>>,
        restriction: &'a str,
    },
    Continuous(Step<'a>),
    Spell(Vec<Step<'a>>),
    Keyword(&'a str),
}
impl Plan<'_> {
    #[must_use]
    pub fn shape(&self) -> Shape {
        match self {
            Self::Triggered { .. } => Shape::Triggered,
            Self::Activated { .. } => Shape::Activated,
            Self::Continuous(_) => Shape::Continuous,
            Self::Spell(_) => Shape::Spell,
            Self::Keyword(_) => Shape::Keyword,
        }
    }
}

/// Exporter results, keyed by template or choice id and then `context/shape`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measurement {
    /// The compiler identity these results describe.
    pub compiler: BTreeMap<String, String>,
    pub triggers: BTreeMap<String, BTreeMap<String, Probe>>,
    pub actions: BTreeMap<String, BTreeMap<String, Probe>>,
    pub continuous: BTreeMap<String, BTreeMap<String, Probe>>,
    /// Each cost part's accepted values alone, plus `combined` for one cost using every kind.
    pub cost_parts: BTreeMap<String, BTreeMap<String, Probe>>,
    pub restrictions: BTreeMap<String, BTreeMap<String, Probe>>,
    pub keywords: BTreeMap<String, BTreeMap<String, Probe>>,
}

/// One template on one probe card: its default rendering and accepted slot values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    pub text: String,
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
    /// For each slot, the values that compiled with every other slot at its default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentError {
    Schema(u32),
    UnknownDomain { template: String, slot: String },
    UnknownDefault { template: String, slot: String },
    DuplicateId(String),
}
impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DocumentError {}

impl Document {
    /// # Errors
    /// Refuses unknown schemas, duplicate ids, missing domains and defaults outside a domain.
    pub fn validate(&self) -> Result<(), DocumentError> {
        if self.schema != SCHEMA {
            return Err(DocumentError::Schema(self.schema));
        }
        let mut ids = std::collections::BTreeSet::new();
        for template in self
            .triggers
            .iter()
            .chain(&self.actions)
            .chain(&self.continuous)
        {
            if !ids.insert(template.id.as_str()) {
                return Err(DocumentError::DuplicateId(template.id.clone()));
            }
            for slot in &template.slots {
                let domain = self
                    .domain(slot)
                    .ok_or_else(|| DocumentError::UnknownDomain {
                        template: template.id.clone(),
                        slot: slot.name.clone(),
                    })?;
                if !domain.iter().any(|choice| choice.value == slot.default) {
                    return Err(DocumentError::UnknownDefault {
                        template: template.id.clone(),
                        slot: slot.name.clone(),
                    });
                }
            }
        }
        Ok(())
    }
    #[must_use]
    pub fn domain<'a>(&'a self, slot: &'a Slot) -> Option<&'a [Choice]> {
        if slot.values.is_empty() {
            self.domains.get(&slot.kind).map(Vec::as_slice)
        } else {
            Some(&slot.values)
        }
    }
    /// The default step for a template.
    #[must_use]
    pub fn step<'a>(&self, template: &'a Template) -> Step<'a> {
        Step {
            template,
            values: template
                .slots
                .iter()
                .map(|slot| (slot.name.clone(), slot.default.clone()))
                .collect(),
        }
    }
    fn fragment(&self, step: &Step<'_>, context: &Context, name: &str, triggered: bool) -> String {
        let mut out = String::new();
        let mut rest = step.template.text.as_str();
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let tail = &rest[open + 1..];
            let Some(close) = tail.find('}') else {
                out.push_str(&rest[open..]);
                return out;
            };
            let token = &tail[..close];
            match self.substitute(token, step, context, name, triggered) {
                Some(text) => out.push_str(&text),
                None => out.push_str(&rest[open..=open + 1 + close]),
            }
            rest = &tail[close + 1..];
        }
        out.push_str(rest);
        out
    }
    /// Placeholders are lower-case identifiers; other braced symbols, such as mana, pass through.
    fn substitute(
        &self,
        token: &str,
        step: &Step<'_>,
        context: &Context,
        name: &str,
        triggered: bool,
    ) -> Option<String> {
        let (key, lower) = token
            .strip_suffix(":lower")
            .map_or((token, false), |key| (key, true));
        if !key.chars().all(|c| c.is_ascii_lowercase() || c == '_') || key.is_empty() {
            return None;
        }
        let text = match key {
            "self" => context.self_noun.clone().unwrap_or_else(|| name.to_owned()),
            "source" => match (&context.trigger_source, triggered) {
                (Some(source), true) => source.clone(),
                _ => context.source.replace("{name}", name),
            },
            "name" => name.to_owned(),
            _ => {
                let slot = step.template.slots.iter().find(|slot| slot.name == key)?;
                let value = step.values.get(key)?;
                self.domain(slot)?
                    .iter()
                    .find(|choice| &choice.value == value)?
                    .printed()
                    .to_owned()
            }
        };
        Some(if lower { text.to_lowercase() } else { text })
    }
    /// Renders one plan as one ability of canonical text.
    #[must_use]
    pub fn render(&self, plan: &Plan<'_>, context: &Context, name: &str) -> String {
        let triggered = matches!(plan, Plan::Triggered { .. });
        let sentence =
            |step: &Step<'_>| capital(&self.fragment(step, context, name, triggered)) + ".";
        let body =
            |actions: &[Step<'_>]| actions.iter().map(sentence).collect::<Vec<_>>().join(" ");
        match plan {
            Plan::Keyword(keyword) => (*keyword).to_owned(),
            Plan::Continuous(step) => sentence(step),
            Plan::Spell(actions) => body(actions),
            Plan::Triggered { trigger, actions } => {
                let Some((first, rest)) = actions.split_first() else {
                    return String::new();
                };
                let opening = capital(&self.fragment(trigger, context, name, true));
                let first = self.fragment(first, context, name, true);
                // A sentence that begins with the card's name keeps its capital.
                let first = if first.starts_with(name) {
                    first
                } else {
                    lower(&first)
                };
                let mut text = format!("{opening}, {first}.");
                for step in rest {
                    text.push(' ');
                    text.push_str(&sentence(step));
                }
                text
            }
            Plan::Activated {
                cost,
                actions,
                restriction,
            } => {
                let cost = cost.replace(
                    "{self}",
                    &context.self_noun.clone().unwrap_or_else(|| name.to_owned()),
                );
                let mut text = format!("{cost}: {}", body(actions));
                if !restriction.is_empty() {
                    text.push(' ');
                    text.push_str(restriction);
                }
                text
            }
        }
    }
}

#[must_use]
pub fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
fn lower(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}
