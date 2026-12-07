"""Bounded lexer and structural parser for compliance documents."""

from __future__ import annotations

from dataclasses import dataclass
import json
import re
import unicodedata


_CASE_ID = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]*")
_ORACLE_ID = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")
_TOKEN = re.compile(
    r"""
    (?P<whitespace>\s+)
    |(?P<comment>\#[^\n]*(?:\n|$))
    |(?P<string>"(?:\\[^\n]|[^"\\\n])*")
    |(?P<prefixed>[$@][A-Za-z_][A-Za-z0-9_]*)
    |(?P<word>[A-Za-z_][A-Za-z0-9_]*)
    |(?P<integer>-?\d+)
    |(?P<operator>->|\+=|==|!=)
    |(?P<symbol>[{}\[\](),;=:.+\-])
    """,
    re.VERBOSE,
)


@dataclass(frozen=True)
class Limits:
    input_bytes: int = 1_048_576
    statements: int = 100_000
    nested_blocks: int = 64
    list_items: int = 100_000


@dataclass(frozen=True, slots=True)
class Span:
    source: str
    line: int
    column: int
    offset: int

    def render(self) -> str:
        return f"{self.source}:{self.line}:{self.column}"


@dataclass(frozen=True, slots=True)
class Token:
    kind: str
    value: str | int
    span: Span

    def semantic(self) -> tuple[str, str | int]:
        return (self.kind, self.value)


@dataclass(frozen=True, slots=True)
class Statement:
    head: tuple[Token, ...]
    children: tuple[Statement, ...] | None
    span: Span

    def semantic(self) -> tuple[tuple[tuple[str, str | int], ...], tuple | None]:
        children = None
        if self.children is not None:
            children = tuple(child.semantic() for child in self.children)
        return (tuple(token.semantic() for token in self.head), children)


@dataclass(frozen=True)
class Document:
    kind: str
    statements: tuple[Statement, ...]
    header: dict[str, object]

    def semantic(self) -> tuple:
        return (self.kind, tuple(statement.semantic() for statement in self.statements))


class SyntaxFailure(ValueError):
    def __init__(self, span: Span, reason: str) -> None:
        super().__init__(f"{span.render()}: {reason}")
        self.span = span
        self.reason = reason


def _read_string(text: str, start: int, span: Span) -> tuple[str, int]:
    index = start + 1
    escaped = False
    has_escape = False
    while index < len(text):
        character = text[index]
        if character == '"' and not escaped:
            if not has_escape:
                return (text[start + 1 : index], index + 1)
            raw = text[start : index + 1]
            try:
                value = json.loads(raw)
            except json.JSONDecodeError as error:
                raise SyntaxFailure(span, f"invalid string escape: {error.msg}") from error
            return (value, index + 1)
        if character == "\n" and not escaped:
            raise SyntaxFailure(span, "string literal contains an unescaped newline")
        if character == "\\" and not escaped:
            escaped = True
            has_escape = True
        else:
            escaped = False
        index += 1
    raise SyntaxFailure(span, "unterminated string literal")


def validate_source(text: str, source: str, limits: Limits) -> None:
    if len(text.encode("utf-8")) > limits.input_bytes:
        raise SyntaxFailure(Span(source, 1, 1, 0), "input exceeds the byte limit")
    if unicodedata.normalize("NFC", text) != text:
        raise SyntaxFailure(Span(source, 1, 1, 0), "input is not Unicode NFC")


def lex(text: str, source: str = "<input>", limits: Limits | None = None) -> list[Token]:
    limits = limits or Limits()
    validate_source(text, source, limits)
    tokens: list[Token] = []
    index = 0
    line = 1
    column = 1
    for match in _TOKEN.finditer(text):
        if match.start() != index:
            break
        next_index = match.end()
        value = match.group()
        kind = match.lastgroup
        assert kind is not None
        if kind in {"whitespace", "comment"}:
            newline_count = value.count("\n")
            if newline_count:
                line += newline_count
                column = len(value) - value.rfind("\n")
            else:
                column += len(value)
            index = next_index
            continue
        span = Span(source, line, column, index)
        if kind == "string":
            if "\\" in value:
                try:
                    value = json.loads(value)
                except json.JSONDecodeError as error:
                    raise SyntaxFailure(span, f"invalid string escape: {error.msg}") from error
            else:
                value = value[1:-1]
            tokens.append(Token("string", value, span))
        elif kind == "prefixed":
            tokens.append(Token("alias" if value[0] == "$" else "definition", value, span))
        elif kind == "word":
            tokens.append(Token("word", value, span))
        elif kind == "integer":
            tokens.append(Token("integer", int(value), span))
        else:
            tokens.append(Token("symbol", value, span))
        column += next_index - index
        index = next_index
    if index != len(text):
        span = Span(source, line, column, index)
        character = text[index]
        if character == '"':
            _read_string(text, index, span)
        if character in "$@":
            raise SyntaxFailure(span, f"{character} must prefix an identifier")
        raise SyntaxFailure(span, f"unexpected character {character!r}")
    tokens.append(Token("eof", "", Span(source, line, column, index)))
    return tokens


class _Parser:
    def __init__(self, tokens: list[Token], limits: Limits) -> None:
        self.tokens = tokens
        self.limits = limits
        self.index = 0
        self.statement_count = 0
        self.list_item_count = 0

    def current(self) -> Token:
        return self.tokens[self.index]

    def advance(self) -> Token:
        token = self.current()
        self.index += 1
        return token

    def parse_statements(self, depth: int = 0, stop_at_brace: bool = False) -> list[Statement]:
        if depth > self.limits.nested_blocks:
            raise SyntaxFailure(self.current().span, "block nesting exceeds the limit")
        statements: list[Statement] = []
        while self.current().kind != "eof":
            if self.current().value == "}":
                if stop_at_brace:
                    self.advance()
                    return statements
                raise SyntaxFailure(self.current().span, "unmatched closing brace")
            statements.append(self.parse_statement(depth))
            self.statement_count += 1
            if self.statement_count > self.limits.statements:
                raise SyntaxFailure(self.current().span, "statement count exceeds the limit")
        if stop_at_brace:
            raise SyntaxFailure(self.current().span, "unterminated block")
        return statements

    def parse_statement(self, depth: int) -> Statement:
        head: list[Token] = []
        square_depth = 0
        tuple_depth = 0
        map_depth = 0
        start = self.current().span
        while True:
            token = self.current()
            if token.kind == "eof":
                raise SyntaxFailure(token.span, "statement requires a semicolon or block")
            value = token.value
            if value == ";" and square_depth == tuple_depth == map_depth == 0:
                self.advance()
                if not head:
                    raise SyntaxFailure(token.span, "empty statement")
                return Statement(tuple(head), None, start)
            if value == "{" and square_depth == tuple_depth == map_depth == 0:
                if head and head[-1].value in {"=", "+="}:
                    map_depth = 1
                    head.append(self.advance())
                    continue
                if not head:
                    raise SyntaxFailure(token.span, "block requires a statement head")
                self.advance()
                children = self.parse_statements(depth + 1, stop_at_brace=True)
                if self.current().value == ";":
                    self.advance()
                return Statement(tuple(head), tuple(children), start)
            if value == "[":
                square_depth += 1
                self.list_item_count += 1
            elif value == "," and square_depth > 0:
                self.list_item_count += 1
            elif value == "]":
                square_depth -= 1
                if square_depth < 0:
                    raise SyntaxFailure(token.span, "unmatched closing bracket")
            elif value == "(":
                tuple_depth += 1
            elif value == ")":
                tuple_depth -= 1
                if tuple_depth < 0:
                    raise SyntaxFailure(token.span, "unmatched closing parenthesis")
            elif value == "{" and map_depth > 0:
                map_depth += 1
            elif value == "}" and map_depth > 0:
                map_depth -= 1
            elif value == "}" and square_depth == tuple_depth == 0:
                raise SyntaxFailure(token.span, "statement requires a semicolon")
            if self.list_item_count > self.limits.list_items:
                raise SyntaxFailure(token.span, "list item count exceeds the limit")
            head.append(self.advance())


def _words(statement: Statement) -> list[str | int]:
    return [token.value for token in statement.head]


def _assignment(statement: Statement) -> tuple[str, object] | None:
    tokens = statement.head
    if statement.children is not None or len(tokens) < 3:
        return None
    if tokens[0].kind != "word" or tokens[1].value != "=":
        return None
    values = tokens[2:]
    if len(values) == 1:
        return (str(tokens[0].value), values[0].value)
    if values[0].value == "[" and values[-1].value == "]":
        items = tuple(token.value for token in values[1:-1] if token.value != ",")
        return (str(tokens[0].value), items)
    return (str(tokens[0].value), tuple(token.semantic() for token in values))


def _require_block(statement: Statement, head: tuple[str, ...]) -> None:
    if statement.children is None or tuple(_words(statement)) != head:
        expected = " ".join(head)
        raise SyntaxFailure(statement.span, f"expected {expected} block")


def _validate_oracle_ref(statement: Statement, position: int, version: int) -> None:
    head = statement.head
    if len(head) <= position:
        return
    marker = head[position]
    if (marker.kind, marker.value) != ("word", "oracle"):
        if version == 5 and marker.kind in {"string", "definition"}:
            raise SyntaxFailure(marker.span, "compliance language 5 requires Oracle IDs for direct card references")
        return
    if version != 5:
        raise SyntaxFailure(marker.span, "Oracle IDs require compliance language 5")
    tail = head[position + 1:]
    if not tail or tail[0].kind != "string" or _ORACLE_ID.fullmatch(str(tail[0].value)) is None:
        raise SyntaxFailure(marker.span, "expected a lowercase quoted Oracle UUID")


def _validate_oracle_player_fields(statement: Statement, version: int) -> bool:
    required = False
    for field in statement.children or ():
        key = field.head[0].value
        if key not in {"companion", "outside_game"}:
            continue
        values = field.head[2:]
        if version != 5:
            if any((token.kind, token.value) == ("word", "oracle") for token in values):
                raise SyntaxFailure(field.span, "Oracle IDs require compliance language 5")
            continue
        if field.children is not None or len(field.head) < 3 or field.head[1].value != "=":
            raise SyntaxFailure(field.span, f"expected {key} = value")
        if key == "outside_game":
            if (len(values) < 2 or (values[0].kind, values[0].value) != ("symbol", "[")
                    or (values[-1].kind, values[-1].value) != ("symbol", "]")):
                raise SyntaxFailure(field.span, "expected an outside-game Oracle ID list")
            values = values[1:-1]
            if not values:
                continue
        elif len(values) != 2:
            raise SyntaxFailure(field.span, "expected a companion Oracle ID")
        if len(values) % 3 != 2:
            raise SyntaxFailure(field.span, "expected Oracle IDs separated by commas")
        for position in range(0, len(values), 3):
            marker, identity = values[position:position + 2]
            if ((marker.kind, marker.value) != ("word", "oracle") or identity.kind != "string"
                    or _ORACLE_ID.fullmatch(str(identity.value)) is None):
                raise SyntaxFailure(marker.span, "expected a lowercase quoted Oracle UUID")
            if position + 2 < len(values):
                separator = values[position + 2]
                if (separator.kind, separator.value) != ("symbol", ","):
                    raise SyntaxFailure(separator.span, "expected a comma between Oracle IDs")
        required = True
    return required


def _validate_oracle_refs(state: Statement, actions: Statement, version: int) -> bool:
    outside_game = False
    for statement in state.children or ():
        name = statement.head[0].value
        if name in {"card", "object"}:
            _validate_oracle_ref(statement, 1, version)
        elif name == "zone":
            for child in statement.children or ():
                if child.head[0].value in {"card", "object"}:
                    _validate_oracle_ref(child, 1, version)
        elif name == "player":
            outside_game |= _validate_oracle_player_fields(statement, version)
    for statement in actions.children or ():
        head = statement.head
        start = 2 if len(head) > 1 and head[1].value == ":" else 0
        if len(head) > start + 1 and head[start + 1].value == "cast":
            _validate_oracle_ref(statement, start + 2, version)
        if (len(head) > start + 4 and head[start + 1].value == "activate"
                and head[start + 3].value == "ability" and head[start + 4].value == "granted"):
            if version != 5:
                raise SyntaxFailure(head[start + 4].span, "granted abilities require compliance language 5")
            tail = head[start + 5:]
            if len(tail) < 3 or tail[0].kind != "alias":
                raise SyntaxFailure(head[start + 4].span, "granted ability requires an effect object alias")
            if (tail[1].kind, tail[1].value) != ("word", "slot"):
                raise SyntaxFailure(tail[1].span, "expected granted ability slot")
            if tail[2].kind != "integer" or not 0 < tail[2].value <= 0xffffffff:
                raise SyntaxFailure(tail[2].span, "granted ability slot must be a positive u32")
    return outside_game


def _validate_input(statements: tuple[Statement, ...]) -> dict[str, object]:
    header: dict[str, object] = {}
    block_index = len(statements)
    allowed = {"compliance", "id", "case", "rules", "oracle", "defaults", "format", "seed", "tags", "covers"}
    for index, statement in enumerate(statements):
        if statement.children is not None:
            block_index = index
            break
        assignment = _assignment(statement)
        if assignment is None:
            raise SyntaxFailure(statement.span, "header field must use name = value")
        name, value = assignment
        if name not in allowed:
            raise SyntaxFailure(statement.span, f"unknown header field {name!r}")
        if name in header:
            raise SyntaxFailure(statement.span, f"duplicate header field {name!r}")
        header[name] = value

    required = ("compliance", "id", "case", "rules", "oracle", "defaults")
    missing = [name for name in required if name not in header]
    if missing:
        span = statements[0].span if statements else Span("<input>", 1, 1, 0)
        raise SyntaxFailure(span, f"missing header field {missing[0]!r}")
    version = header["compliance"]
    if version not in (3, 5):
        raise SyntaxFailure(statements[0].span, "unsupported compliance version")
    case_id = header["id"]
    if not isinstance(case_id, str) or _CASE_ID.fullmatch(case_id) is None:
        raise SyntaxFailure(statements[0].span, "id must be a stable dotted identifier")

    blocks = statements[block_index:]
    cursor = 0
    if cursor < len(blocks) and _words(blocks[cursor]) == ["definitions"]:
        _require_block(blocks[cursor], ("definitions",))
        if version == 5 and blocks[cursor].children:
            raise SyntaxFailure(blocks[cursor].span, "compliance language 5 requires published cards")
        cursor += 1
    if cursor >= len(blocks):
        raise SyntaxFailure(statements[-1].span, "missing state block")
    _require_block(blocks[cursor], ("state",))
    cursor += 1
    if cursor >= len(blocks):
        raise SyntaxFailure(statements[-1].span, "missing actions block")
    _require_block(blocks[cursor], ("actions",))
    if _validate_oracle_refs(blocks[cursor - 1], blocks[cursor], version):
        # Keep the negotiated capability on compact prepared cases as well.
        header["oracle_id_outside_game"] = True
    cursor += 1
    if cursor != len(blocks):
        raise SyntaxFailure(blocks[cursor].span, "unexpected top-level statement")
    return header


def parse_document(
    text: str,
    kind: str,
    source: str = "<input>",
    limits: Limits | None = None,
) -> Document:
    active_limits = limits or Limits()
    # A version 4 template runs standalone as its version 3 expansion with the defaults (template.py).
    from . import template
    if template.is_template(text):
        try:
            text = template.expand_input(text)
        except template.TemplateError as error:
            raise SyntaxFailure(Span(source, 1, 1, 0), f"template: {error}") from error
    parser = _Parser(lex(text, source, active_limits), active_limits)
    statements = tuple(parser.parse_statements())
    if kind != "input":
        raise ValueError(f"custom syntax is only valid for input, not {kind!r}")
    header = _validate_input(statements)
    return Document(kind, statements, header)


def validate_document_limits(document: Document, limits: Limits) -> None:
    """Recheck resource bounds after a typed rewrite of an already parsed tree."""
    statement_count = 0
    list_item_count = 0

    def visit(statements: tuple[Statement, ...], depth: int, span: Span) -> None:
        nonlocal statement_count, list_item_count
        if depth > limits.nested_blocks:
            raise SyntaxFailure(span, "block nesting exceeds the limit")
        for statement in statements:
            square_depth = 0
            for token in statement.head:
                if token.value == "[":
                    square_depth += 1
                    list_item_count += 1
                elif token.value == "," and square_depth > 0:
                    list_item_count += 1
                elif token.value == "]":
                    square_depth -= 1
                if list_item_count > limits.list_items:
                    raise SyntaxFailure(token.span, "list item count exceeds the limit")
            if statement.children is not None:
                visit(statement.children, depth + 1, statement.span)
            statement_count += 1
            if statement_count > limits.statements:
                raise SyntaxFailure(statement.span, "statement count exceeds the limit")

    span = document.statements[0].span if document.statements else Span("<input>", 1, 1, 0)
    visit(document.statements, 0, span)


def _token_text(token: Token) -> str:
    if token.kind == "string":
        return json.dumps(token.value, ensure_ascii=False)
    return str(token.value)


def _render_head(tokens: tuple[Token, ...]) -> str:
    output = ""
    previous = ""
    for token in tokens:
        text = _token_text(token)
        if not output:
            output = text
        elif text in {",", "]", ")", ".", ":"}:
            output += text
        elif previous in {"[", "(", "."}:
            output += text
        else:
            output += " " + text
        if text == ",":
            output += " "
        previous = text
    return output


def print_document(document: Document) -> str:
    lines: list[str] = []

    def render(statement: Statement, depth: int) -> None:
        indent = "  " * depth
        head = _render_head(statement.head)
        if statement.children is None:
            lines.append(f"{indent}{head};")
            return
        if not statement.children:
            lines.append(f"{indent}{head} {{}}")
            return
        lines.append(f"{indent}{head} {{")
        for child in statement.children:
            render(child, depth + 1)
        lines.append(f"{indent}}}")

    for index, statement in enumerate(document.statements):
        if index and statement.children is not None:
            lines.append("")
        render(statement, 0)
    return "\n".join(lines) + "\n"
