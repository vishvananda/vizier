"""Compliance templates: a `compliance = 4` case declares a subject and typed parameters, and expands to an
ordinary `compliance = 3` case, standalone with its defaults or as an instance with a real card and bindings.

A parameter's type is its default's: an integer (`bonus = 1`), a word (`color = green`), a list of words or
strings (`colors = [white, blue]`, `supertypes = ["Legendary"]`), a quoted string, or an ordered kind-to-count map
(`pool = { white: 1, colorless: 2 }`). A placeholder `%{name}` renders the value; integer placeholders may
also be sums and differences (`%{2 + bonus}`). A binding is written as the value's spelling (an integer stays
an integer), or `none` when the card lacks the fact; a line whose `%{name?}` placeholder is bound `none` is
omitted from the expansion, and `none` anywhere else is invalid.

Expansion is text in, text out. It reads only strings, comments, braces, words and `%{...}` placeholders, so the
version 3 lexer, parser and adapters never see version 4 syntax. The Rust base crate
(`vizier-compliance-core::template`) implements the same rules against the same vectors
(`compliance/spec/vectors/templates`); see design/compliance-templates.md.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from functools import lru_cache
import json
import re

VERSION = 4
_HEADER = re.compile(r"^compliance\s*=\s*(\d+)\s*;", re.MULTILINE)
_NAME = re.compile(r"[a-z_][a-z0-9_]*")
_WORD = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
_INTEGER = re.compile(r"-?\d+")
_TOKEN = re.compile(r'"(?:[^"\\]|\\.)*"|[A-Za-z_][A-Za-z0-9_]*|-?\d+|[,:]|\s+|.')
# The spelling of a binding whose card lacks the fact: its `%{name?}` line is omitted.
ABSENT_SPELLING = "none"


class TemplateError(ValueError):
    pass


@dataclass(frozen=True)
class Word:
    """A word value: an identifier such as `white`, rendered bare."""
    name: str


@dataclass(frozen=True)
class Items:
    """A list value: words and strings, rendered `[white, blue]` or `["Legendary"]`; `[]` when empty."""
    values: tuple[Word | str, ...] = ()


@dataclass(frozen=True)
class Counts:
    """An ordered kind-to-count map, rendered `{ white: 1, colorless: 2 }`; `{}` when empty."""
    entries: tuple[tuple[str, int], ...] = ()


Value = int | Word | str | Items | Counts


class _Absent:
    """A binding of `none`: the card lacks the fact, so the line of its `%{name?}` placeholder is omitted."""

    def __repr__(self) -> str:
        return "ABSENT"


ABSENT = _Absent()


@dataclass(frozen=True)
class Template:
    subject: str
    parameters: dict[str, Value] = field(default_factory=dict)
    default_card: str | None = None


@dataclass(frozen=True)
class Instance:
    case_id: str
    card: str
    tags: tuple[str, ...]
    # A binding is an integer or the spelling of a value (`"white"`, `'["Legendary"]'`, `"{ red: 1 }"`,
    # `"none"`), as the support records and manifests carry it.
    bindings: dict[str, int | str] = field(default_factory=dict)


def kind(value: Value) -> str:
    """A parameter's type is its default's kind."""
    if type(value) is int:
        return "integer"
    if isinstance(value, Word):
        return "word"
    if isinstance(value, str):
        return "string"
    if isinstance(value, Items):
        return "list"
    if isinstance(value, Counts):
        return "map"
    raise TemplateError(f"not a template value: {value!r}")


def render(value: Value) -> str:
    """The canonical spelling of a value, which is also how its placeholder expands."""
    if type(value) is int:
        return str(value)
    if isinstance(value, Word):
        return value.name
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, Items):
        return "[" + ", ".join(item.name if isinstance(item, Word) else json.dumps(item) for item in value.values) + "]"
    if isinstance(value, Counts):
        if not value.entries:
            return "{}"
        return "{ " + ", ".join(f"{name}: {count}" for name, count in value.entries) + " }"
    raise TemplateError(f"not a template value: {value!r}")


def _tokens(text: str) -> list[str]:
    return [token for token in _TOKEN.findall(text) if not token.isspace()]


def _items(inner: str) -> Items:
    values, expect_item = [], True
    for token in _tokens(inner):
        if expect_item:
            if token.startswith('"'):
                try:
                    values.append(json.loads(token))
                except json.JSONDecodeError as error:
                    raise TemplateError(f"list item is not a string: {token!r}") from error
            elif _WORD.fullmatch(token):
                values.append(Word(token))
            else:
                raise TemplateError(f"list item is not a word or a string: {token!r}")
        elif token != ",":
            raise TemplateError(f"list items are separated by commas: {inner!r}")
        expect_item = not expect_item
    if values and expect_item:
        raise TemplateError(f"list ends with a separator: {inner!r}")
    return Items(tuple(values))


def _counts(inner: str) -> Counts:
    tokens = _tokens(inner)
    entries: list[tuple[str, int]] = []
    while tokens:
        if len(tokens) < 3 or not _WORD.fullmatch(tokens[0]) or tokens[1] != ":" or not _INTEGER.fullmatch(tokens[2]):
            raise TemplateError(f"map entries are `word: integer`: {inner!r}")
        if any(name == tokens[0] for name, _ in entries):
            raise TemplateError(f"map names {tokens[0]!r} twice")
        entries.append((tokens[0], int(tokens[2])))
        tokens = tokens[3:]
        if tokens:
            if tokens[0] != "," or len(tokens) == 1:
                raise TemplateError(f"map entries are separated by commas: {inner!r}")
            tokens = tokens[1:]
    return Counts(tuple(entries))


def parse_value(spelling: str) -> Value:
    """Read a typed value. Only bindings can use `none`."""
    text = spelling.strip()
    if _INTEGER.fullmatch(text):
        return int(text)
    if text == ABSENT_SPELLING:
        raise TemplateError("none is not a value; only a binding may be none")
    if _WORD.fullmatch(text):
        return Word(text)
    if text.startswith('"'):
        try:
            value = json.loads(text)
            value.encode("utf-8")
        except (json.JSONDecodeError, UnicodeEncodeError) as error:
            raise TemplateError(f"invalid string: {text!r}") from error
        return value
    if text.startswith("[") and text.endswith("]"):
        return _items(text[1:-1])
    if text.startswith("{") and text.endswith("}"):
        return _counts(text[1:-1])
    raise TemplateError(f"value is not an integer, a word, a string, a list or a map: {spelling!r}")


def parse_binding(value: int | str) -> Value | _Absent:
    """A binding as the record or manifest carries it: an integer, or a value's spelling, or `none`."""
    if type(value) is int:
        return value
    if not isinstance(value, str):
        raise TemplateError(f"binding is not an integer or a spelling: {value!r}")
    if value.strip() == ABSENT_SPELLING:
        return ABSENT
    return parse_value(value)


def binding(value: Value | _Absent) -> int | str:
    """The record form of a bound value: an integer stays one, anything else is its spelling."""
    if value is ABSENT:
        return ABSENT_SPELLING
    return value if type(value) is int else render(value)


def version(text: str) -> int | None:
    found = _HEADER.search(text)
    return int(found.group(1)) if found else None


def is_template(text: str) -> bool:
    return version(text) == VERSION


def _scan(text: str):
    """(kind, start, end) over the text: string, comment, placeholder, open, close, word, other."""
    index = 0
    while index < len(text):
        char = text[index]
        if char == '"':
            end = index + 1
            while end < len(text) and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            yield "string", index, end + 1
            index = end + 1
        elif char == "#":
            end = text.find("\n", index)
            end = len(text) if end < 0 else end
            yield "comment", index, end
            index = end
        elif text.startswith("%{", index):
            end = text.find("}", index)
            if end < 0 or "\n" in text[index:end]:
                raise TemplateError("unterminated placeholder")
            yield "placeholder", index, end + 1
            index = end + 1
        elif char == "{":
            yield "open", index, index + 1
            index += 1
        elif char == "}":
            yield "close", index, index + 1
            index += 1
        elif char.isalpha() or char in "_@$":
            end = index + 1
            while end < len(text) and (text[end].isalnum() or text[end] == "_"):
                end += 1
            yield "word", index, end
            index = end
        else:
            yield "other", index, index + 1
            index += 1


@lru_cache(maxsize=1_024)
def _blocks(text: str) -> tuple[tuple[str, int, int, int], ...]:
    """Top-level blocks: (name, start of the name, open brace, end after the closing brace)."""
    found, depth, last_word, opened = [], 0, None, None
    for kind, start, end in _scan(text):
        if kind == "word" and depth == 0:
            last_word = (text[start:end], start)
        elif kind == "open":
            if depth == 0:
                opened = (last_word, start)
            depth += 1
        elif kind == "close":
            depth -= 1
            if depth < 0:
                raise TemplateError("unbalanced braces")
            if depth == 0 and opened is not None:
                (name, name_start), brace = opened
                found.append((name, name_start, brace, end))
    if depth:
        raise TemplateError("unbalanced braces")
    return tuple(found)


def _statements(body: str) -> list[str]:
    """`;`-terminated statements and `name { ... }` blocks of one block body, at its own depth; comments are
    blanked first."""
    body = "".join(" " * (end - at) if kind == "comment" else body[at:end] for kind, at, end in _scan(body))
    parts, depth, start = [], 0, 0
    for kind, at, end in _scan(body):
        if kind == "open":
            depth += 1
        elif kind == "close":
            depth -= 1
            if depth == 0:
                parts.append(body[start:end].strip())
                start = end
        elif kind == "other" and body[at] == ";" and depth == 0:
            parts.append(body[start:at].strip())
            start = end
    if body[start:].strip():
        raise TemplateError(f"unterminated template statement {body[start:].strip()!r}")
    return [part for part in parts if part]


# Thousands of instances expand a few hundred templates. Readers do not change the parsed result.
@lru_cache(maxsize=1_024)
def parse(text: str) -> Template:
    """The template block of a version 4 case."""
    blocks = [block for block in _blocks(text) if block[0] == "template"]
    if len(blocks) != 1:
        raise TemplateError("a compliance = 4 case declares exactly one template block")
    _, _, brace, end = blocks[0]
    subject, default_card, parameters = None, None, {}
    for statement in _statements(text[brace + 1:end - 1]):
        found = re.fullmatch(r"subject\s+@([A-Za-z_][A-Za-z0-9_]*)(?:\s+from\s+(.+))?", statement, re.DOTALL)
        if found:
            if subject is not None:
                raise TemplateError("a template names one subject")
            subject, spelling = found.groups()
            if spelling is not None:
                default_card = parse_value(spelling)
                if not isinstance(default_card, str) or not default_card.strip():
                    raise TemplateError("a template subject default needs a quoted card name")
        elif statement.startswith("parameters") and statement.endswith("}"):
            body = statement[len("parameters"):].strip()
            if not body.startswith("{"):
                raise TemplateError("parameters must be a block")
            for item in _statements(body[1:-1]):
                name, equals, spelling = item.partition("=")
                name = name.strip()
                if not equals or _NAME.fullmatch(name) is None or name in parameters:
                    raise TemplateError(f"parameter must be a new name = value: {item!r}")
                try:
                    parameters[name] = parse_value(spelling)
                except TemplateError as error:
                    raise TemplateError(f"parameter {name}: {error}") from error
        else:
            raise TemplateError(f"unknown template statement {statement!r}")
    if subject is None:
        raise TemplateError("a template names its subject")
    return Template(subject, parameters, default_card)


def evaluate(expression: str, values: dict[str, int]) -> int:
    """`name`, `integer`, or a sum and difference of them; nothing else. Terms and operators alternate, and a
    term may be a negative literal (`bonus - -1` is `bonus + 1`). Every named parameter must be an integer."""
    invalid = TemplateError(f"placeholder is not integer arithmetic over names: {expression!r}")
    rest = "".join(expression.split())
    total, sign, expect_term = 0, 1, True
    while rest:
        if expect_term:
            match = re.match(r"-?\d+|[a-z_][a-z0-9_]*", rest)
            if match is None or (match.end() < len(rest) and rest[match.end()] not in "+-"):
                raise invalid
            term = match.group(0)
            if _NAME.fullmatch(term):
                if term not in values:
                    raise TemplateError(f"placeholder names an undeclared parameter {term!r}")
                value = values[term]
                if value is ABSENT:
                    raise TemplateError(f"placeholder uses the absent parameter {term!r} outside %{{{term}?}}")
                if type(value) is not int:
                    raise TemplateError(f"placeholder arithmetic needs integers; {term!r} is a {kind(value)}")
                total += sign * value
            else:
                total += sign * int(term)
            rest = rest[match.end():]
        else:
            sign = 1 if rest[0] == "+" else -1
            rest = rest[1:]
        expect_term = not expect_term
    if expect_term:
        raise invalid
    return total


def placeholder(expression: str, values: dict) -> str | None:
    """What `%{expression}` expands to: a value's spelling or an integer sum; None for a `%{name?}` whose
    parameter is absent, which omits the line."""
    text = "".join(expression.split())
    optional = text.endswith("?")
    name = text[:-1] if optional else text
    if _NAME.fullmatch(name) and (optional or name in values):
        if name not in values:
            raise TemplateError(f"placeholder names an undeclared parameter {name!r}")
        value = values[name]
        if value is ABSENT:
            if optional:
                return None
            raise TemplateError(f"placeholder uses the absent parameter {name!r} outside %{{{name}?}}")
        return render(value)
    if optional:
        raise TemplateError(f"only a parameter name may be optional: {expression!r}")
    return str(evaluate(expression, values))


def substitute(text: str, values: dict) -> str:
    """The text with every placeholder expanded; a line whose optional placeholder is absent is omitted."""
    found = [(start, end, placeholder(text[start + 2:end - 1], values))
             for kind_, start, end in _scan(text) if kind_ == "placeholder"]
    omitted = []
    for start, end, rendered in found:
        if rendered is None:
            line_start = text.rfind("\n", 0, start) + 1
            line_end = text.find("\n", end)
            omitted.append((line_start, len(text) if line_end < 0 else line_end + 1))
    out, last = [], 0
    for start, end, rendered in found:
        line = next((span for span in omitted if span[0] <= start < span[1]), None)
        if line is not None:
            if line[0] >= last:
                out.append(text[last:line[0]])
                last = line[1]
            continue
        out.append(text[last:start])
        out.append(rendered)
        last = end
    return "".join(out) + text[last:]


def _values(template: Template, instance: Instance | None) -> dict:
    """The parameter values an expansion renders: the defaults, with the instance's bindings parsed and typed."""
    values: dict = dict(template.parameters)
    for name, bound in sorted((instance.bindings if instance else {}).items()):
        if name not in template.parameters:
            raise TemplateError(f"binding names an undeclared parameter {name!r}")
        try:
            value = parse_binding(bound)
        except TemplateError as error:
            raise TemplateError(f"binding {name}: {error}") from error
        declared = kind(template.parameters[name])
        if value is not ABSENT and kind(value) != declared:
            raise TemplateError(f"binding {name} is a {kind(value)}; the template declares a {declared}")
        values[name] = value
    return values


def _cut_line(text: str, start: int, end: int) -> str:
    """Remove text[start:end] with the indentation before it and the newline after it."""
    line_start = text.rfind("\n", 0, start) + 1
    if text[line_start:start].strip() == "":
        start = line_start
        if text[:start].endswith("\n\n"):
            start -= 1  # and the blank line that separated it from what came before
    if text.startswith("\n", end):
        end += 1
    return text[:start] + text[end:]


def _subject_text(text: str) -> str:
    """Mask strings and comments while keeping the original character offsets."""
    masked = {"string": '"', "comment": " "}
    return "".join(masked[kind] * (end - at) if kind in masked else text[at:end]
                   for kind, at, end in _scan(text))


def _place_subject(text: str, subject: str, default_card: str | None, card: str | None) -> str:
    """Check and expand a local or catalog subject."""
    visible = _subject_text(text)
    placed = list(re.finditer(r"\bcard\s+@" + re.escape(subject) + r"\s+as\s+\$", visible))
    uses = len(re.findall(r"@" + re.escape(subject) + r"\b", visible))
    if default_card is not None:
        if len(placed) != 1 or uses != 1:
            raise TemplateError(f"the catalog subject @{subject} must appear only in its placement")
        match = placed[0]
        name = card if card is not None else default_card
        return text[:match.start()] + f"card {json.dumps(name)} as $" + text[match.end():]
    definitions = [block for block in _blocks(text) if block[0] == "definitions"]
    pattern = re.compile(r"\bcard\s+@" + re.escape(subject) + r"\s*\{")
    defined = [m for m in pattern.finditer(visible) if definitions and definitions[0][2] < m.start() < definitions[0][3]]
    if len(defined) != 1 or len(placed) != 1 or uses != 2:
        raise TemplateError(f"the template must define @{subject} once and place it exactly once")
    if card is None:
        return text
    match = placed[0]
    text = text[:match.start()] + f"card {json.dumps(card)} as $" + text[match.end():]
    match = pattern.search(_subject_text(text))
    depth, end = 0, None
    for kind, start, stop in _scan(text[match.end() - 1:]):
        depth += {"open": 1, "close": -1}.get(kind, 0)
        if kind == "close" and depth == 0:
            end = match.end() - 1 + stop
            break
    line_start = text.rfind("\n", 0, match.start()) + 1
    begin = line_start if text[line_start:match.start()].strip() == "" else match.start()
    text = text[:begin] + text[end:].lstrip("\n")
    return re.sub(r"^definitions\s*\{\s*\}\n+", "", text, flags=re.MULTILINE)


def _header(text: str, name: str, value: str) -> str:
    pattern = re.compile(r"^" + name + r"\s*=\s*[^;\n]*;", re.MULTILINE)
    if pattern.search(text) is None:
        raise TemplateError(f"the template must declare its {name} header")
    return pattern.sub(lambda _: f"{name} = {value};", text, count=1)


def expand_input(text: str, instance: Instance | None = None) -> str:
    """The version 3 case: standalone with the defaults, or the instance with its card and bindings."""
    if not is_template(text):
        if "%{" in text or any(block[0] == "template" for block in _blocks(text)):
            raise TemplateError("templates and placeholders need compliance = 4")
        if instance is not None:
            raise TemplateError("an instance needs a compliance = 4 template")
        return text
    template = parse(text)
    values = _values(template, instance)
    template_id = re.search(r'^id\s*=\s*"([^"]+)"\s*;', text, re.MULTILINE)
    if template_id is None:
        raise TemplateError("the template must declare its id header")
    _, start, _, end = next(block for block in _blocks(text) if block[0] == "template")
    text = _cut_line(text, start, end)
    text = _HEADER.sub("compliance = 3;", text, count=1)
    text = _place_subject(text, template.subject, template.default_card, instance.card if instance else None)
    if instance is not None:
        text = _header(text, "id", json.dumps(instance.case_id))
        text = _header(text, "case", json.dumps(
            f"{instance.card} in the place of the generic card of {template_id.group(1)}"))
        text = _header(text, "tags", json.dumps(list(instance.tags)))
    return substitute(text, values)


def expand_check(check: str, template_text: str, instance: Instance | None = None) -> str:
    """The template's check with its placeholders evaluated for the same instance."""
    if not is_template(template_text):
        if "%{" in check:
            raise TemplateError("placeholders need a compliance = 4 template")
        return check
    return substitute(check, _values(parse(template_text), instance))
