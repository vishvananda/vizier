//! Measures every template on every probe card through a game compiler.
use crate::document::{
    Context, CostChoice, Document, Measurement, Plan, Probe, Shape, Step, Template, render_cost,
};
use std::collections::BTreeMap;

/// The outcome of compiling one probe card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub accepted: bool,
    pub syntax: Option<String>,
    pub canonical: Option<String>,
    pub refusal: Option<String>,
}

/// A pinned game compiler, called only through its public authoring entry points.
pub trait Compiler {
    /// Identifies the compiler and base content the measurement describes.
    fn identity(&self) -> BTreeMap<String, String>;
    fn compile(&mut self, context: &Context, shape: Shape, text: &str) -> Outcome;
}

/// The probe card's printed name, used for `{name}` and self-reference.
#[must_use]
pub fn probe_name(context: &Context) -> &str {
    context
        .card
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Template Probe")
}

struct Run<'a, C> {
    document: &'a Document,
    compiler: &'a mut C,
}
impl<C: Compiler> Run<'_, C> {
    /// Each part's values alone, then one cost using an accepted value of every part.
    fn cost_parts(&mut self, context: &Context, filler: &[Step<'_>]) -> BTreeMap<String, Probe> {
        let mut parts = BTreeMap::new();
        let mut combined = Vec::new();
        for part in &self.document.cost_parts {
            let mut first = None;
            let mut accepted = Vec::new();
            for choice in &part.values {
                let cost = render_cost(&[CostChoice {
                    part,
                    choice,
                    count: 1,
                }]);
                let plan = Plan::Activated {
                    cost: &cost,
                    actions: filler.to_vec(),
                    restriction: "",
                };
                let measured = self.probe(context, &plan);
                if measured.accepted {
                    if accepted.is_empty() {
                        combined.push(CostChoice {
                            part,
                            choice,
                            count: 1,
                        });
                    }
                    accepted.push(choice.value.clone());
                }
                first.get_or_insert(measured);
            }
            let mut probe = first.unwrap_or_default();
            probe.values.insert("value".into(), accepted);
            parts.insert(part.id.clone(), probe);
        }
        if !combined.is_empty() {
            let cost = render_cost(&combined);
            let plan = Plan::Activated {
                cost: &cost,
                actions: filler.to_vec(),
                restriction: "",
            };
            parts.insert("combined".into(), self.probe(context, &plan));
        }
        parts
    }
    fn probe(&mut self, context: &Context, plan: &Plan<'_>) -> Probe {
        let text = self.document.render(plan, context, probe_name(context));
        let outcome = self.compiler.compile(context, plan.shape(), &text);
        Probe {
            text,
            accepted: outcome.accepted,
            syntax: outcome.syntax,
            canonical: outcome.canonical,
            refusal: outcome.refusal,
            values: BTreeMap::new(),
        }
    }
    /// Measures the default step, then each slot's values with the others at their defaults.
    fn template<'t>(
        &mut self,
        context: &Context,
        template: &'t Template,
        plan: impl Fn(Step<'t>) -> Plan<'t>,
    ) -> Probe {
        let base = self.document.step(template);
        let mut probe = self.probe(context, &plan(base.clone()));
        for slot in &template.slots {
            let domain = self.document.domain(slot).unwrap_or_default();
            let mut accepted = Vec::new();
            for choice in domain {
                let ok = if choice.value == slot.default {
                    probe.accepted
                } else {
                    let mut step = base.clone();
                    step.values.insert(slot.name.clone(), choice.value.clone());
                    self.probe(context, &plan(step)).accepted
                };
                if ok {
                    accepted.push(choice.value.clone());
                }
            }
            probe.values.insert(slot.name.clone(), accepted);
        }
        probe
    }
}

/// Measures the whole document. Results never change the templates themselves.
/// Keys are `context/shape`: the same action can be admitted after a cost but not
/// after a trigger, so each frame is measured separately.
pub fn measure(document: &Document, compiler: &mut impl Compiler) -> Measurement {
    let mut result = Measurement {
        compiler: compiler.identity(),
        ..Measurement::default()
    };
    let (Some(filler), Some(opening)) = (document.actions.first(), document.triggers.first())
    else {
        return result;
    };
    let mut run = Run { document, compiler };
    for context in &document.contexts {
        let has = |shape| context.shapes.contains(&shape);
        let key = |shape: Shape| format!("{}/{}", context.id, shape.name());
        let cost = document.default_cost.as_str();
        let filler = || vec![document.step(filler)];
        if has(Shape::Triggered) {
            for template in &document.triggers {
                let probe = run.template(context, template, |trigger| Plan::Triggered {
                    trigger,
                    actions: filler(),
                });
                record(
                    &mut result.triggers,
                    &template.id,
                    key(Shape::Triggered),
                    probe,
                );
            }
        }
        for shape in [Shape::Triggered, Shape::Activated, Shape::Spell]
            .into_iter()
            .filter(|shape| has(*shape))
        {
            for template in &document.actions {
                let probe = run.template(context, template, |step| match shape {
                    Shape::Triggered => Plan::Triggered {
                        trigger: document.step(opening),
                        actions: vec![step],
                    },
                    Shape::Activated => Plan::Activated {
                        cost,
                        actions: vec![step],
                        restriction: "",
                    },
                    Shape::Spell | Shape::Continuous | Shape::Keyword => Plan::Spell(vec![step]),
                });
                record(&mut result.actions, &template.id, key(shape), probe);
            }
        }
        if has(Shape::Continuous) {
            for template in &document.continuous {
                let probe = run.template(context, template, Plan::Continuous);
                record(
                    &mut result.continuous,
                    &template.id,
                    key(Shape::Continuous),
                    probe,
                );
            }
        }
        if has(Shape::Activated) {
            for (id, probe) in run.cost_parts(context, &filler()) {
                record(&mut result.cost_parts, &id, key(Shape::Activated), probe);
            }
            for choice in document
                .restrictions
                .iter()
                .filter(|choice| !choice.value.is_empty())
            {
                let plan = Plan::Activated {
                    cost,
                    actions: filler(),
                    restriction: &choice.value,
                };
                let probe = run.probe(context, &plan);
                record(
                    &mut result.restrictions,
                    &choice.value,
                    key(Shape::Activated),
                    probe,
                );
            }
        }
        if has(Shape::Keyword) {
            for choice in &document.keywords {
                let probe = run.probe(context, &Plan::Keyword(&choice.value));
                record(
                    &mut result.keywords,
                    &choice.value,
                    key(Shape::Keyword),
                    probe,
                );
            }
        }
    }
    result
}

fn record(
    into: &mut BTreeMap<String, BTreeMap<String, Probe>>,
    id: &str,
    key: String,
    probe: Probe,
) {
    into.entry(id.to_owned()).or_default().insert(key, probe);
}
