use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use proc_macro2::{LineColumn, Span, TokenStream, TokenTree};
use sha2::{Digest, Sha256};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

const FUNCTION_LIMIT: usize = 240;
const DISPATCH_LIMIT: usize = 360;
const DISPATCH_ARMS: usize = 8;
const CATCH_ALL_LIMIT: usize = 250;

type AuditKey = [u8; 32];

/// Cache successful audits by exact source and module path. The policy and
/// parser versions are shared inputs. Errors are always recomputed.
pub(super) struct AuditCache {
    path: PathBuf,
    policy: Sha256,
    previous: BTreeSet<AuditKey>,
    current: BTreeSet<AuditKey>,
}

impl AuditCache {
    pub(super) fn open(path: PathBuf) -> Self {
        let mut policy = Sha256::new();
        policy.update(include_bytes!("source_size.rs"));
        policy.update(include_bytes!("../../Cargo.lock"));
        let previous = fs::read(&path).map_or_else(
            |_| BTreeSet::new(),
            |bytes| bytes.as_chunks::<32>().0.iter().copied().collect(),
        );
        Self {
            path,
            policy,
            previous,
            current: BTreeSet::new(),
        }
    }

    pub(super) fn inspect(&mut self, source: &str, relative: &Path, violations: &mut Vec<String>) {
        let physical_lines = source.lines().count();
        if physical_lines <= FUNCTION_LIMIT {
            return;
        }
        let mut key = self.policy.clone();
        let path = relative.as_os_str().as_encoded_bytes();
        key.update(path.len().to_le_bytes());
        key.update(path);
        key.update(source);
        let key = key.finalize().into();
        if self.previous.contains(&key) {
            self.current.insert(key);
            return;
        }
        let before = violations.len();
        inspect(source, relative, physical_lines, violations);
        // No spans escape the inspection. Drop this file's lexer source map
        // before inspecting another file.
        proc_macro2::extra::invalidate_current_thread_spans();
        if violations.len() == before {
            self.current.insert(key);
        }
    }

    pub(super) fn save(self) -> io::Result<()> {
        if self.current == self.previous {
            return Ok(());
        }
        let bytes: Vec<u8> = self.current.into_iter().flatten().collect();
        let temporary = self.path.with_extension("new");
        fs::write(&temporary, bytes)?;
        fs::rename(temporary, self.path)
    }
}

fn module_limit(relative: &Path) -> (&'static str, usize) {
    // Use workspace-relative paths independent of the host path separator.
    let path = relative.to_string_lossy().replace('\\', "/");
    match path.as_str() {
        "crates/vizier-content-magic/src/model.rs"
        | "crates/vizier-magic/src/game/types.rs"
        | "crates/vizier-rules/src/model.rs" => ("model", 1_800),
        "crates/vizier-client-protocol/src/public_mtg.rs" => ("interface", 2_400),
        _ => ("implementation", 3_000),
    }
}

fn inspect(source: &str, relative: &Path, physical_lines: usize, violations: &mut Vec<String>) {
    let path = relative.display();
    let source = without_shebang(source);
    let tree = match source.parse::<TokenStream>() {
        Ok(tokens) => tokens,
        Err(error) => {
            violations.push(format!("{path}: Rust tokenization failed: {error}"));
            return;
        }
    };
    let doc_lines = std::iter::once(None)
        .chain(source.lines().map(|line| {
            (line.contains("///")
                || line.contains("//!")
                || line.contains("/**")
                || line.contains("/*!"))
            .then_some(line)
        }))
        .collect::<Vec<_>>();
    let mut rows = vec![0; physical_lines + 1];
    mark_code_rows(tree.clone(), &doc_lines, &mut rows);
    for line in 1..rows.len() {
        rows[line] += rows[line - 1];
    }
    let (role, limit) = module_limit(relative);
    let count = rows.last().copied().unwrap_or_default();
    if count > limit {
        violations.push(format!(
            "{path}: {count} code lines exceeds the {role} limit of {limit}"
        ));
    }
    if matches!(
        relative.file_stem().and_then(|name| name.to_str()),
        Some("common" | "misc" | "utils" | "helpers")
    ) && physical_lines > CATCH_ALL_LIMIT
    {
        violations.push(format!(
            "{path}: catch-all module exceeds {CATCH_ALL_LIMIT} physical lines"
        ));
    }
    match syn::parse2::<syn::File>(tree) {
        Ok(file) => FunctionAudit {
            path: relative,
            rows: &rows,
            violations,
        }
        .visit_file(&file),
        Err(error) => {
            let line = error.span().start().line;
            violations.push(format!(
                "{path}:{line}: Rust syntax could not be audited: {error}"
            ));
        }
    }
}

fn without_shebang(source: &str) -> &str {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    if let Some(after_hash_bang) = source.strip_prefix("#!")
        && !after_hash_bang.trim_start().starts_with('[')
    {
        // Preserve the newline so all spans still use the original line numbers.
        return source.find('\n').map_or("", |newline| &source[newline..]);
    }
    source
}

fn mark_code_rows(tokens: TokenStream, doc_lines: &[Option<&str>], rows: &mut [usize]) {
    for token in tokens {
        let span = token.span();
        // The lexer drops ordinary comments and synthesizes attributes for
        // documentation comments. Their spans still point at the comment.
        let start = span.start();
        if is_doc_comment(start, doc_lines) {
            continue;
        }
        if let TokenTree::Group(group) = token {
            mark_span(group.span_open(), rows);
            mark_code_rows(group.stream(), doc_lines, rows);
            mark_span(group.span_close(), rows);
        } else {
            rows[start.line..=span.end().line].fill(1);
        }
    }
}

fn is_doc_comment(start: LineColumn, doc_lines: &[Option<&str>]) -> bool {
    let Some(line) = doc_lines[start.line] else {
        return false;
    };
    let offset = if line.is_ascii() {
        start.column
    } else {
        line.char_indices()
            .nth(start.column)
            .map_or(line.len(), |(byte, _)| byte)
    };
    let tail = &line[offset..];
    tail.starts_with("//") || tail.starts_with("/*")
}

fn mark_span(span: Span, rows: &mut [usize]) {
    let start = span.start().line;
    let end = span.end().line;
    rows[start..=end].fill(1);
}

struct FunctionAudit<'a> {
    path: &'a Path,
    rows: &'a [usize],
    violations: &'a mut Vec<String>,
}

impl FunctionAudit<'_> {
    fn check(
        &mut self,
        subject: impl Display,
        start: Span,
        end: Span,
        has_dispatch: impl FnOnce() -> bool,
    ) {
        let line = start.start().line;
        let length = self.rows[end.end().line] - self.rows[line - 1];
        if length <= FUNCTION_LIMIT {
            return;
        }
        let limit = if has_dispatch() {
            DISPATCH_LIMIT
        } else {
            FUNCTION_LIMIT
        };
        if length > limit {
            let path = self.path.display();
            self.violations.push(format!(
                "{path}:{line}: {subject} has {length} code lines (limit {limit})"
            ));
        }
    }

    fn check_function(&mut self, signature: &syn::Signature, body: &syn::Block) {
        self.check(
            &signature.ident,
            signature.span(),
            body.brace_token.span.close(),
            || {
                let mut dispatch = Dispatch::default();
                dispatch.visit_block(body);
                dispatch.0
            },
        );
    }
}

impl<'ast> Visit<'ast> for FunctionAudit<'_> {
    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        self.check_function(&function.sig, &function.block);
        visit::visit_item_fn(self, function);
    }

    fn visit_impl_item_fn(&mut self, function: &'ast syn::ImplItemFn) {
        self.check_function(&function.sig, &function.block);
        visit::visit_impl_item_fn(self, function);
    }

    fn visit_trait_item_fn(&mut self, function: &'ast syn::TraitItemFn) {
        if let Some(body) = &function.default {
            self.check_function(&function.sig, body);
        }
        visit::visit_trait_item_fn(self, function);
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        let span = closure.span();
        self.check("closure", span, span, || {
            let mut dispatch = Dispatch::default();
            dispatch.visit_expr(&closure.body);
            dispatch.0
        });
        visit::visit_expr_closure(self, closure);
    }

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        if let Some(name) = &item.ident {
            self.check(
                name,
                item.mac.path.span(),
                item.mac.delimiter.span().close(),
                || false,
            );
        }
        visit::visit_item_macro(self, item);
    }
}

#[derive(Default)]
struct Dispatch(bool);

impl<'ast> Visit<'ast> for Dispatch {
    fn visit_expr_match(&mut self, decision: &'ast syn::ExprMatch) {
        self.0 |= decision.arms.len() >= DISPATCH_ARMS;
        if !self.0 {
            visit::visit_expr_match(self, decision);
        }
    }
}
