//! Read-only, untyped Rust AST inventory. A scan candidate is not a proven inefficiency.
use std::collections::BTreeMap;
use std::{error::Error, fs, process::Command};

use serde_json::{Value, json};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprMethodCall, Member};

const ITERATORS: &[&str] = &[
    "iter",
    "iter_mut",
    "into_iter",
    "values",
    "values_mut",
    "keys",
    "range",
    "drain",
    "chunks",
    "chunks_mut",
    "windows",
];
const CONSUMERS: &[&str] = &[
    "map",
    "filter",
    "filter_map",
    "flat_map",
    "find",
    "find_map",
    "any",
    "all",
    "fold",
    "try_fold",
    "for_each",
    "try_for_each",
    "position",
    "rposition",
    "take_while",
    "skip_while",
    "inspect",
    "map_while",
    "reduce",
    "try_reduce",
    "scan",
];

// These names also occur on constant-time or user-defined APIs. Keep them
// separate from iterator starts: without types, a clone need not copy rows and
// `contains` need not be linear. A collect may materialize an already-recorded
// iterator, so rows count call sites, never distinct traversals or their cost.
fn bulk_kind(name: &str) -> Option<&'static str> {
    match name {
        "clone" | "cloned" | "copied" | "clone_from" | "to_owned" | "into_owned" | "to_vec"
        | "to_vec_in" | "clone_from_slice" | "copy_from_slice" | "copy_within" => {
            Some("copy_candidate")
        }
        "collect" | "collect_into" | "from_iter" => Some("materialization_candidate"),
        "sort"
        | "sort_by"
        | "sort_by_key"
        | "sort_by_cached_key"
        | "sort_unstable"
        | "sort_unstable_by"
        | "sort_unstable_by_key"
        | "select_nth_unstable"
        | "select_nth_unstable_by"
        | "select_nth_unstable_by_key" => Some("ordering_candidate"),
        "retain" | "retain_mut" | "extract_if" | "drain_filter" | "dedup" | "dedup_by"
        | "dedup_by_key" | "truncate" | "clear" | "split_off" | "append" | "extend"
        | "extend_from_slice" | "extend_from_within" | "resize" | "resize_with" | "fill"
        | "fill_with" | "reverse" | "rotate_left" | "rotate_right" => Some("bulk_candidate"),
        "contains" | "contains_key" | "contains_value" => Some("membership_candidate"),
        _ => None,
    }
}

fn repeats_callback(name: &str) -> bool {
    CONSUMERS.contains(&name)
        || matches!(
            name,
            "retain"
                | "retain_mut"
                | "extract_if"
                | "drain_filter"
                | "dedup_by"
                | "dedup_by_key"
                | "sort_by"
                | "sort_by_key"
                | "sort_by_cached_key"
                | "sort_unstable_by"
                | "sort_unstable_by_key"
                | "select_nth_unstable_by"
                | "select_nth_unstable_by_key"
                | "resize_with"
                | "fill_with"
                | "max_by"
                | "max_by_key"
                | "min_by"
                | "min_by_key"
                | "is_sorted_by"
                | "is_sorted_by_key"
                | "partition"
        )
}

fn method_kind(call: &ExprMethodCall) -> Option<&'static str> {
    let name = call.method.to_string();
    iterator_kind(call)
        .or_else(|| bulk_kind(&name))
        .or_else(|| {
            let consumer = CONSUMERS.contains(&name.as_str())
                || matches!(
                    name.as_str(),
                    "count"
                        | "sum"
                        | "product"
                        | "last"
                        | "min"
                        | "max"
                        | "max_by"
                        | "max_by_key"
                        | "min_by"
                        | "min_by_key"
                        | "is_sorted"
                        | "is_sorted_by"
                        | "is_sorted_by_key"
                        | "partition"
                        | "unzip"
                );
            (consumer && !has_iterator(&call.receiver)).then_some("unresolved_iterator_consumer")
        })
}

fn test_attributes(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("test")
            || matches!(&attribute.meta, syn::Meta::List(list)
                if list.path.is_ident("cfg") && list.tokens.to_string() == "test")
    })
}

fn unwrap_expr(expression: &Expr) -> &Expr {
    match expression {
        Expr::Reference(value) => unwrap_expr(&value.expr),
        Expr::Paren(value) => unwrap_expr(&value.expr),
        Expr::Group(value) => unwrap_expr(&value.expr),
        _ => expression,
    }
}

fn family(expression: &Expr) -> Option<String> {
    match unwrap_expr(expression) {
        Expr::MethodCall(call) => Some(call.method.to_string()),
        Expr::Field(field) => match &field.member {
            Member::Named(name) => Some(name.to_string()),
            Member::Unnamed(_) => None,
        },
        Expr::Path(path) => path.path.segments.last().map(|part| part.ident.to_string()),
        _ => None,
    }
}

fn iterator_kind(call: &ExprMethodCall) -> Option<&'static str> {
    let name = call.method.to_string();
    match name.as_str() {
        "active_objects" | "objects_in_game" => return Some("game_objects"),
        "active_effects" => return Some("game_effects"),
        "active_relations" => return Some("game_relations"),
        "in_game" => {
            return match family(&call.receiver).as_deref() {
                Some("objects") => Some("game_objects"),
                Some("effects") => Some("game_effects"),
                Some("relations") => Some("game_relations"),
                Some("records") => Some("game_records"),
                _ => None,
            };
        }
        _ => {}
    }
    if ITERATORS.contains(&name.as_str()) {
        return Some(match unwrap_expr(&call.receiver) {
            Expr::MethodCall(receiver) => match receiver.method.to_string().as_str() {
                "objects" => "objects_adapter",
                "effects" => "effects_adapter",
                "relations" => "relations_adapter",
                "records" => "records_adapter",
                "objects_in" => "region_members",
                _ => "collection",
            },
            Expr::Field(field) => match &field.member {
                Member::Named(name) => match name.to_string().as_str() {
                    "instances" => "game_instances",
                    "players" | "player_ring" | "teams" => "participants",
                    "cards" | "faces" | "abilities" | "tokens" => "definition_or_owned_list",
                    _ => "collection",
                },
                Member::Unnamed(_) => "collection",
            },
            _ => "collection",
        });
    }
    // FlowContext/RulesQuery return iterators directly. These names also occur
    // on state views: resolving their actual types requires a compiler analysis.
    if CONSUMERS.contains(&name.as_str()) {
        return match unwrap_expr(&call.receiver) {
            Expr::MethodCall(receiver) => match receiver.method.to_string().as_str() {
                "objects" => Some("objects_adapter"),
                "effects" => Some("effects_adapter"),
                "relations" => Some("relations_adapter"),
                _ => None,
            },
            _ => None,
        };
    }
    None
}

fn has_iterator(expression: &Expr) -> bool {
    match unwrap_expr(expression) {
        Expr::MethodCall(call) => iterator_kind(call).is_some() || has_iterator(&call.receiver),
        _ => false,
    }
}

struct Census<'source> {
    file: String,
    lines: Vec<&'source str>,
    functions: Vec<String>,
    test: bool,
    repeated_depth: usize,
    rows: Vec<Value>,
    macro_count: usize,
}

impl Census<'_> {
    fn record(&mut self, span: proc_macro2::Span, kind: &str, operation: &str) {
        let start = span.start();
        let function = self.functions.join("::");
        let reference_name = [
            "reference",
            "validate",
            "canonical",
            "serialize",
            "snapshot",
        ]
        .iter()
        .any(|part| function.contains(part));
        self.rows.push(json!({
            "file": self.file,
            "line": start.line,
            "column": start.column + 1,
            "function": function,
            "category": kind,
            "operation": operation,
            "syntactic_repeated_depth": self.repeated_depth,
            "test_source": self.test,
            "reference_or_validation_name": reference_name,
            "source_line": self.lines.get(start.line.saturating_sub(1)).copied().unwrap_or("").trim(),
        }));
    }
}

impl<'ast> Visit<'ast> for Census<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let previous = self.test;
        self.test |= test_attributes(&node.attrs);
        self.functions.push(node.sig.ident.to_string());
        visit::visit_item_fn(self, node);
        self.functions.pop();
        self.test = previous;
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        let previous = self.test;
        self.test |= test_attributes(&node.attrs);
        self.functions.push(node.sig.ident.to_string());
        visit::visit_impl_item_fn(self, node);
        self.functions.pop();
        self.test = previous;
    }

    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.functions.push(node.sig.ident.to_string());
        visit::visit_trait_item_fn(self, node);
        self.functions.pop();
    }

    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        let previous = self.test;
        self.test |= node.ident == "tests" || test_attributes(&node.attrs);
        visit::visit_item_mod(self, node);
        self.test = previous;
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        let previous = self.test;
        self.test |= test_attributes(&node.attrs);
        visit::visit_item_impl(self, node);
        self.test = previous;
    }

    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if let Some(kind) = method_kind(node) {
            self.record(node.method.span(), kind, &node.method.to_string());
        }
        self.visit_expr(&node.receiver);
        if let Some(arguments) = &node.turbofish {
            self.visit_angle_bracketed_generic_arguments(arguments);
        }
        let repeated = repeats_callback(&node.method.to_string());
        for argument in &node.args {
            let closure = repeated && matches!(unwrap_expr(argument), Expr::Closure(_));
            self.repeated_depth += usize::from(closure);
            self.visit_expr(argument);
            self.repeated_depth -= usize::from(closure);
        }
    }

    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let Expr::Path(path) = unwrap_expr(&node.func)
            && path.path.segments.len() > 1
            && let Some(segment) = path.path.segments.last()
            && let Some(kind) = bulk_kind(&segment.ident.to_string())
        {
            let name = segment.ident.to_string();
            self.record(segment.ident.span(), kind, &name);
            self.visit_expr(&node.func);
            for argument in &node.args {
                let closure =
                    repeats_callback(&name) && matches!(unwrap_expr(argument), Expr::Closure(_));
                self.repeated_depth += usize::from(closure);
                self.visit_expr(argument);
                self.repeated_depth -= usize::from(closure);
            }
            return;
        }
        visit::visit_expr_call(self, node);
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        if !has_iterator(&node.expr) {
            self.record(node.expr.span(), "for_collection", "for");
        }
        self.visit_expr(&node.expr);
        self.repeated_depth += 1;
        self.visit_block(&node.body);
        self.repeated_depth -= 1;
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.repeated_depth += 1;
        visit::visit_expr_while(self, node);
        self.repeated_depth -= 1;
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.repeated_depth += 1;
        visit::visit_expr_loop(self, node);
        self.repeated_depth -= 1;
    }

    fn visit_macro(&mut self, _node: &'ast syn::Macro) {
        self.macro_count += 1;
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut roots = std::env::args().skip(1).collect::<Vec<_>>();
    if roots.is_empty() {
        roots = [
            "crates/vizier-magic/src/game",
            "crates/vizier-magic/src/state",
            "crates/vizier-engine/src",
            "crates/vizier-core/src",
        ]
        .map(str::to_owned)
        .into();
    }
    let files = Command::new("rg")
        .arg("--files")
        .args(&roots)
        .args(["-g", "*.rs"])
        .output()?;
    if !files.status.success() {
        return Err(String::from_utf8_lossy(&files.stderr).into_owned().into());
    }
    let names = String::from_utf8(files.stdout)?;
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    let mut parsed = 0;
    let mut macros = 0;
    for file in names.lines() {
        let source = fs::read_to_string(file)?;
        let syntax = match syn::parse_file(&source) {
            Ok(syntax) => syntax,
            Err(error) => {
                failures.push(json!({"file": file, "error": error.to_string()}));
                continue;
            }
        };
        let mut census = Census {
            file: file.to_owned(),
            lines: source.lines().collect(),
            functions: Vec::new(),
            test: file.contains("/tests/")
                || file.contains("_tests")
                || file.contains("test_support"),
            repeated_depth: 0,
            rows: Vec::new(),
            macro_count: 0,
        };
        census.visit_file(&syntax);
        parsed += 1;
        macros += census.macro_count;
        rows.extend(census.rows);
    }
    rows.sort_by_key(|row| {
        (
            row["file"].as_str().unwrap().to_owned(),
            row["line"].as_u64().unwrap(),
            row["column"].as_u64().unwrap(),
        )
    });
    let mut counts = BTreeMap::<String, usize>::new();
    for row in &rows {
        if row["test_source"] == false {
            *counts
                .entry(row["category"].as_str().unwrap().to_owned())
                .or_default() += 1;
        }
    }
    let failed = !failures.is_empty();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "method": "Untyped Rust AST census of iterator starts, for-loop inputs, and possible bulk/copy/membership/materialization/ordering operations. Rows are call-site candidates, not unique traversals or proven inefficiencies. Method names do not prove receiver types: clones may share storage and membership may be indexed. Unresolved iterator consumers expose some helper-returned iterators; macros, indirect calls and unnamed library operations still hide work. Receiver scope requires manual/type analysis. Repeated depth includes recognized repeated callbacks but is syntactic, not a call-graph or cardinality estimate. Test/reference labels are heuristics; all rows are retained.",
            "roots": roots, "files_parsed": parsed, "parse_failures": failures,
            "unexpanded_macro_occurrences": macros, "non_test_categories": counts, "scans": rows,
        }))?
    );
    if failed {
        std::process::exit(2);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
