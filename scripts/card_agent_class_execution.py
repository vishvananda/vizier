"""Generate admitted templates, then use the ordinary checked candidate path."""

import json
import os
from pathlib import Path
import tempfile

import card_agent_class_assignment as assignment
import card_agent_contract as contract
import card_agent_coordinator as coordinator
import card_agent_draft as draft
import card_agent_foundation_selection as foundation_selection
import card_agent_model_group_proof as model_groups
import card_class_admission as admission
import card_class_cases as classes
from card_set import set_context


def accepted_cards(root, job):
    """Each assigned card's accepted candidate row, read from its own set's source."""
    selected = []
    for code, cards in contract.cards_by_set(job).items():
        path = set_context(code, root).candidates
        source = draft.read_bounded(draft.safe_file(root, path.relative_to(root).as_posix()))
        rows = [json.loads(line) for line in source.decode('utf-8').splitlines() if line]
        by_id = {card['oracle_id']: card for card in rows}
        if len(rows) != len(by_id):
            raise ValueError('template source repeats an Oracle identity')
        for card in cards:
            row = by_id.get(card['oracle_id'])
            if row is None or coordinator.card_packet(code, {'blockers': []}, row) != card:
                raise ValueError('template assignment differs from accepted card source')
            selected.append(row)
    return selected


def fresh_inventories(job, response):
    """The fresh admission's inventory for each assigned card in its own set, and nothing else."""
    generated = response['generated']
    expected = {(contract.card_set(card), card['oracle_id']) for card in job['cards']}
    if {(code, identity) for code, rows in generated.items() for identity in rows} != expected:
        return {}
    return {identity: generated[code][identity] for code, identity in sorted(expected)}


def generate(root: Path, job):
    assignment.validate(job)
    if draft.changed_paths(root, job['base_commit']):
        raise ValueError('template generation requires a clean accepted worktree')
    rows = accepted_cards(root, job)
    # One fresh checkout proves every card; each renders its cases in its own set.
    response = admission.generate_at_commit(root, job['base_commit'], rows)
    generated = fresh_inventories(job, response)
    if assignment.descriptor(generated) != job[assignment.FIELD]:
        raise ValueError('fresh template admission differs from the reserved assignment')
    if draft.changed_paths(root, job['base_commit']):
        raise ValueError('template worktree changed during fresh admission')
    outputs = []
    for row in generated.values():
        for relative, text in row['files'].items():
            path = draft.safe_file(root, relative)
            if path.exists():
                source = draft.safe_file(root, str(Path(relative).with_suffix('.mtg')))
                if not source.is_file() or classes.GENERATED_TAG not in source.read_text():
                    raise ValueError('template generation refuses a hand-authored case: ' + relative)
            outputs.append((path, text))
    # Preflight the complete grant before writing into this isolated worktree.
    for path, text in outputs:
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(mode='w', encoding='utf-8', dir=path.parent,
                                         prefix='.class-', delete=False) as stream:
            temporary = Path(stream.name)
            try:
                stream.write(text)
                stream.flush()
                os.replace(temporary, path)
            finally:
                temporary.unlink(missing_ok=True)
    # A card's instances run from their templates; its support record lists them before promotion cites them.
    for card in job['cards']:
        listed = job[assignment.FIELD]['cards'][card['oracle_id']].get('instances')
        if listed:
            classes.write_instances(Path(root), contract.card_set(card), card['oracle_id'], listed)
    for identity, row in job[assignment.FIELD]['cards'].items():
        foundation_selection.select(root, job, [identity, *row['foundation_cases']])
    assignment.check_files(root, job)


def run(paths, job, runner, keep_worktree):
    import card_agent_migration_conversion as conversion
    # No model runs on either path. Without this record the fleet release census reads the model journal as an
    # invocation that never finished and retains the editor's slot (template conversion fc0a1e73, 2026-10-15).
    model_groups.no_model(model_groups.prepare(paths, job))
    if conversion.applies(job):
        # A template migration converts verified cards' hand cases, with no model either.
        return conversion.run(paths, job, runner, keep_worktree)
    runner.write_state(paths, 'generating-templates')
    generate(paths['worktree'], job)
    environment = runner.agent_environment(paths, job)
    for command in ('check', 'gates'):
        runner.run_tools(paths, environment, command)
    runner.persist_tool_state(paths)
    result = {'contract': runner.contract.RESULT_CONTRACT, 'schema_version': 1, 'job_id': job['job_id'],
              'decision': 'completed', 'summary': 'Generated the admitted foundation templates.',
              'case_ids': job['evidence']['foundation_cases'] + job['evidence']['set_cases'],
              'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
              'remaining_clauses': [], 'commit_message': 'Add generated card cases', 'reason': ''}
    runner.contract.parse_result(result, job)
    paths['result'].write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    return runner.package_completed(paths, job, environment, result, keep_worktree,
                                    {'generated_without_model': True}, executor_checked=True)
