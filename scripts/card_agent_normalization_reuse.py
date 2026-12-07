"""Reuse a round's retained normalization stages when their inputs are unchanged.

A full preflight normalizes the candidate in three committed stages: the
publication artifacts, the test inventory and the characterization refresh
(four on the fallback path, whose bench board refresh follows publication;
`card_agent_optimistic_execution.normalization_stages`). Batch 04cb4ce2's
round 1 ran them twice, 12.5 and 7 minutes. A stage's result
is a function of the committed tree it reads and of the executor tooling that
runs it, so each completed stage is retained in the round's preflight directory
under a digest of those inputs: the tree without the paths the stage wrote, the
tool version and the command. A later attempt in the same round adopts a stage
when that digest matches and its committed tree is exactly the tree the stage
produced, so the adopted result is the one the stage would commit again; any
other tree runs the stage. The adopted step names the attempt it came from.

The record is per round because the bundle's process evidence is: a reused
stage's command ran in an earlier attempt of the same executor. That is the
proof adoption needs, and the record alone cannot give it: batch 8037cbf1's
round 1 retained a stage the model had run by hand through this module, the
gate adopted it, and the export refused the bundle because no executor-owned
process group had run that command. So an attempt adopts only a stage whose
retained command is among the process groups the executor observed stop in
its own earlier attempts (`owned`); without that census nothing is adopted.

Each stage's record also names the evidence it left beside its log, and
adoption copies only that. The same round's retry adopted the publication
stage, whose copy brought the earlier attempt's `characterization/` along,
and the fresh characterization stage then refused to create its own output
directory. A record that cannot be read, a stage whose retained evidence is
gone or whose copy would land on an existing path, degrades to running the
stage; it never refuses.
"""

import hashlib
import json
from pathlib import Path
import shutil
import subprocess

import card_agent_optimistic as staging
import card_agent_reports as reports
from card_agent_integrator_lease import save
from card_agent_paths import ROOT


# v2 names the evidence each stage left; v1 records are ignored and rewritten.
CONTRACT = 'card-normalization-reuse-v2'
RECORD = 'normalization-reuse.json'
PLACEHOLDER = '<attempt>'
# Evidence a stage leaves beside its log, which later checks read from the attempt directory.
EVIDENCE = ('characterization', 'publication-preparation.json')


def tool_version():
    """The executor that runs the stages: its commit and the tested tooling digest the authority binds."""
    from workflow_test_lane import binding
    return {'executor_commit': staging.git(ROOT, 'rev-parse', 'HEAD'),
            'tooling_input_digest': binding(ROOT)['input_digest']}


def portable(command, directory):
    """The command with its attempt directory replaced, so two attempts' commands compare."""
    return [str(argument).replace(str(directory), PLACEHOLDER) for argument in command]


def input_digest(root, tree, outputs, tool, command):
    """The inputs a stage reads: every committed path but the ones it writes, its tool and its command."""
    excluded = set(outputs)
    entries = staging.git(root, 'ls-tree', '-r', '-z', tree).split('\0')
    kept = sorted(entry for entry in entries if entry and entry.split('\t', 1)[1] not in excluded)
    encoded = json.dumps({'contract': CONTRACT, 'tool': tool, 'command': command, 'inputs': kept}, sort_keys=True)
    return hashlib.sha256(encoded.encode()).hexdigest()


def outputs(root, before, after):
    """The paths a stage wrote: what its commit changed, deletions included."""
    if before == after:
        return []
    return staging.git(root, 'diff', '--name-only', '--no-renames', before, after, '--').splitlines()


def load(path):
    """The round's record, or None when there is none or it cannot be read as one."""
    try:
        if path.is_symlink() or not path.is_file():
            return None
        value = json.loads(path.read_bytes())
    except (OSError, ValueError):
        return None  # A partial or corrupt record is no record; the first stage to run rewrites it.
    if not isinstance(value, dict) or value.get('contract') != CONTRACT or not isinstance(value.get('stages'), list):
        return None
    return value


def owned_commands(groups):
    """The commands the executor observed stop in owned process groups, as the bundle counts them."""
    if groups is None:
        return None
    return {tuple(group['command']) for group in groups
            if isinstance(group, dict) and group.get('stopped') is True and isinstance(group.get('command'), list)}


class Stages:
    """The round's retained stage records, read and extended by one attempt's normalization.

    `owned` is the census of process groups the executor itself ran to completion in
    this round's earlier attempts. Only their stages are adoptable; None adopts nothing.
    """

    def __init__(self, directory, manifest_digest, *, tool=None, owned=None):
        self.directory = Path(directory)
        self.path = self.directory.parent / RECORD
        self.manifest_digest = manifest_digest
        self.tool = tool_version() if tool is None else tool
        self.owned = owned_commands(owned)
        value = load(self.path)
        self.stages = [stage for stage in value['stages'] if isinstance(stage, dict)] if value else []

    def present(self):
        """The evidence names this attempt's directory holds now."""
        return {name for name in EVIDENCE if (self.directory / name).exists() or (self.directory / name).is_symlink()}

    def reusable(self, root, index, command):
        """The retained stage whose result the committed tree already holds, or None."""
        if not self.owned:
            return None
        command = portable(command, self.directory)
        tree = staging.git(root, 'rev-parse', 'HEAD^{tree}')
        for stage in self.stages:
            try:
                if self.matches(root, stage, index, command, tree):
                    return stage
            except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError):
                continue  # A record this attempt cannot read exactly is one it runs instead.
        return None

    def matches(self, root, stage, index, command, tree):
        if (stage['index'] != index or stage['command'] != command or stage['tool'] != self.tool
                or stage['manifest_digest'] != self.manifest_digest or stage['post_tree'] != tree
                or input_digest(root, tree, stage['outputs'], self.tool, command) != stage['key']):
            return False
        retained, step = Path(stage['directory']), stage['step']
        if retained == self.directory or not retained.is_dir():
            return False
        # The executor ran this exact command, in that attempt, and observed its group stop.
        if tuple(step['command']) not in self.owned or portable(step['command'], retained) != command:
            return False
        log = Path(step['log']['path'])
        if not log.is_relative_to(retained) or reports.describe(log, required=False) != step['log']:
            return False
        if not isinstance(stage['evidence'], list) or any(name not in EVIDENCE for name in stage['evidence']):
            return False
        for name in stage['evidence']:
            source, destination = retained / name, self.directory / name
            if source.is_symlink() or not source.exists() or destination.exists() or destination.is_symlink():
                return False
        return True

    def adopt(self, root, stage):
        """The retained step as this attempt's, with the evidence the stage left copied beside this attempt's logs."""
        retained = Path(stage['directory'])
        for name in stage['evidence']:
            source, destination = retained / name, self.directory / name
            if source.is_dir():
                shutil.copytree(source, destination, symlinks=False)
            else:
                shutil.copyfile(source, destination)
        # The chain of step commits must lead to this attempt's HEAD, whose tree is the retained result.
        return {**stage['step'], 'commit': staging.git(root, 'rev-parse', 'HEAD'),
                'reused': {'contract': CONTRACT, 'from': stage['directory'], 'key': stage['key'],
                           'retained_commit': stage['step']['commit']}}

    def retain(self, root, index, command, before, step, evidence):
        """Record a stage that ran: its input digest, what it wrote, the tree it left and the evidence it added."""
        post = staging.git(root, 'rev-parse', 'HEAD^{tree}')
        written = outputs(root, before, post)
        command = portable(command, self.directory)
        stage = {'index': index, 'command': command, 'tool': self.tool, 'manifest_digest': self.manifest_digest,
                 'key': input_digest(root, before, written, self.tool, command), 'pre_tree': before,
                 'post_tree': post, 'outputs': written, 'directory': str(self.directory), 'step': step,
                 'evidence': sorted(evidence)}
        self.stages = [item for item in self.stages if item.get('index') != index] + [stage]
        save(self.path, {'contract': CONTRACT, 'stages': self.stages})
        return stage
