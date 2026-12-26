"""Adapter process, case loading and comparison. All parsing and all comparison is the project's own runner code."""
from dataclasses import replace
import json
import os
from pathlib import Path
import re
import subprocess
import threading
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True


def temporary_files(settings=HERE.parent / "host.json"):
    """host.json can name a folder for temporary files ("tmp"), for a host whose /tmp is a RAM disk. A TMPDIR that is set wins."""
    folder = json.loads(settings.read_text()).get("tmp") if settings.is_file() else None
    if folder and "TMPDIR" not in os.environ:
        os.environ["TMPDIR"] = os.path.expanduser(folder)
        Path(os.environ["TMPDIR"]).mkdir(parents=True, exist_ok=True)


temporary_files()
if (HERE / "root/compliance/runner").is_dir():
    sys.path.insert(0, str(HERE / "root/compliance/runner"))
from mtg_compliance import corpus as C, protocol, syntax  # noqa: E402
from mtg_compliance.check_format import _render_fact, deserialize_check, deserialize_observation  # noqa: E402
from mtg_compliance.expectation import _match_predicate, compare_case_result  # noqa: E402
from mtg_compliance.messages import ExpectedResult  # noqa: E402

BYTES = 64 * 1024 * 1024
ADAPTER, PACK = HERE / "bin/vizier-compliance-adapter", HERE / "wave.vzc"
BOUNDARIES = ("native", "player-view")
LIMIT = 60  # seconds for one case


class Adapter:
    """A persistent process. `run(text)` uses the native boundary; with `paired`, name the boundary."""

    def __init__(self, command=ADAPTER, pack=PACK, paired=False):
        self.args = [str(command), "--oracle-pack", str(pack)] + (["--paired-boundaries"] if paired else []) + ["batch"]
        self.process, self.n = None, 0

    def start(self):
        self.process = subprocess.Popen(self.args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.process.stdin.write(b"MTCB 2\n")
        self.process.stdin.flush()
        protocol.read_ready(self.process.stdout, 1024, BYTES)

    def run(self, source, boundary=None):
        """(result code, payload). A process that stops counts as a fault, code 4."""
        if self.process is None or self.process.poll() is not None:
            self.start()
        self.n += 1
        data = source.encode() if isinstance(source, str) else source
        # A case that never ends is a fault of the engine, not a reason to wait.
        late, process = [], self.process
        guard = threading.Timer(LIMIT, lambda: (late.append(True), process.kill()))
        guard.start()
        try:
            protocol.write_case(self.process.stdin, self.n, (boundary.encode() + b"\n" if boundary else b"") + data)
            frame = protocol.read_result(self.process.stdout, 1024, BYTES)
        except (protocol.ProtocolError, BrokenPipeError) as error:
            self.process.kill()
            self.process.wait()
            self.process = None
            return 4, (f"adapter stopped: no answer in {LIMIT} seconds" if late else f"adapter stopped: {error}").encode()
        finally:
            guard.cancel()
        return frame.result_code, frame.payload

    def close(self):
        if self.process is not None:
            self.process.stdin.close()
            self.process.wait(timeout=60)
            self.process = None


def judge(check, code, payload):
    """Failure texts against the text of a .check file. An empty list is a pass. The texts hold observed values."""
    return [f.message for f in compare_case_result(deserialize_check(check.encode(), "check"), code, payload)]


def expectation(check):
    return deserialize_check(check.encode(), "check")


def fact_name(predicate):
    reference = getattr(predicate, "fact", None) or predicate.collection
    return _render_fact(reference)


def differing(expected, code, payload):
    """Names of the facts that differ, without values."""
    if code != 0 or expected.result is ExpectedResult.ILLEGAL:
        return []
    facts = deserialize_observation(payload, "observation").facts
    return [fact_name(p) for p in expected.final_assertions if _match_predicate(p, facts) is not None]


def load(task, path):
    """The project's own loader. It enforces the corpus rules for set cases."""
    manifest = C._load_toml(HERE / "root/compliance/corpus.conf")
    limits = C._limits(manifest)
    root = Path(task)
    case = C._parse_case(root, path, path.with_suffix(".check"), path.read_bytes(), path.with_suffix(".check").read_bytes(), limits)
    if text := case.source.decode():
        release = {k: re.search(rf'^\s*{k}\s*=\s*"([^"]*)"', text, re.M) for k in ("rules", "oracle")}
        for key, field in (("rules", "rules_release"), ("oracle", "oracle_release")):
            if not release[key] or release[key][1] != manifest[field]:
                raise C.CorpusError(f"{path.name}: {key} must be {manifest[field]!r}")
    return case, limits


def with_policy(case, limits):
    """The case with the final checkpoint and the final replay of the full suite."""
    return C.apply_execution_policy(case, C.ExecutionPolicy(checkpoint="final", replay="final"), limits).source


def actions(document):
    return list(document.statements[-1].children or ())


def with_actions(document, children):
    last = replace(document.statements[-1], children=tuple(children))
    return syntax.print_document(replace(document, statements=(*document.statements[:-1], last)))


def less_mana(document):
    """(player, kind, script) for each kind of declared mana, with one mana of that kind less."""
    text = syntax.print_document(document)
    for pool in re.finditer(r"\bmana\s+(\w+)\s*=\s*\{([^{}]*)\}", text):
        for part in re.finditer(r"(\w+)\s*:\s*(\d+)", pool[2]):
            if int(part[2]):
                at = pool.start(2) + part.start(2)
                yield pool[1], part[1], text[:at] + str(int(part[2]) - 1) + text[at + len(part[2]):]


def text_of(statement):
    head = " ".join(syntax._token_text(t) for t in statement.head)
    return head if statement.children is None else head + " { " + "; ".join(text_of(c) for c in statement.children) + " }"


def words(statement):
    return [t.value for t in statement.head]


def diagnostic(payload):
    text = payload.decode("utf8", "replace").strip()
    return "" if text.startswith("observation") else text[:300]


def dumps(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))
