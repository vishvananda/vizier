"""Retain actual prerequisite output for the catalog's read-only reviewer."""

from contextlib import redirect_stdout
import io
import json
from pathlib import Path

import card_agent_evidence as evidence
import card_agent_publish as publisher
import card_agent_resources as resources
import card_agent_review as review

CONTRACT = "card-catalog-execution-evidence-v1"


def capture(repo, directory, subject):
    repo, directory = Path(repo), Path(directory)
    patch = subject["patch"]
    binding = {"contract": CONTRACT, "subject_digest": review.digest(subject),
               "commit": patch["target"], "tree": patch["tree"], "tests": patch["required_tests"]}
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / (binding["subject_digest"] + ".checks.json")
    if path.exists() or path.is_symlink():
        if path.is_symlink() or not path.is_file():
            raise ValueError("catalog execution evidence must be a regular retained file")
        value = json.loads(path.read_bytes())
        if (not isinstance(value, dict) or set(value) != {*binding, "status", "output", "output_sha256"}
                or any(value[key] != item for key, item in binding.items())
                or value["status"] != "passed" or not isinstance(value["output"], str)
                or review.digest(value["output"]) != value["output_sha256"]):
            raise ValueError("catalog execution evidence changed its exact binding or output")
        return value
    def exact_checkout():
        if (publisher.git(repo, "rev-parse", "HEAD") != patch["target"]
                or publisher.git(repo, "status", "--porcelain", "--untracked-files=no")):
            raise ValueError("catalog prerequisite execution needs its clean exact target")
    exact_checkout()
    with redirect_stdout(io.StringIO()) as output:
        evidence.check_exact_rust_tests(repo, patch["required_tests"], resources.verification_environment())
    exact_checkout()
    value = {**binding, "status": "passed", "output": output.getvalue(),
             "output_sha256": review.digest(output.getvalue())}
    if len(review.canonical_bytes(value)) > 30000:
        raise ValueError("catalog prerequisite output exceeds its complete review evidence bound")
    publisher.retain(path, review.canonical_bytes(value))
    return value
