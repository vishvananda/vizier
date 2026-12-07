import unittest

from card_agent_optimistic_execution import rebaseline_summary

RECORD = {'contract': 'card-characterization-rebaseline-v1', 'status': 'proven',
          'base_commit': 'a' * 40, 'source_commit': 'b' * 40, 'changed_state_hashes': 2,
          'rebaselined_cases': ['one.mtg', 'two.mtg'],
          'proof': {'sha256': 'p' * 64}, 'base_probe': {'sha256': 'q' * 64},
          'source_probe': {'sha256': 'r' * 64}}


def case(name, *, trace='t' * 64, chain='c' * 64, state='s' * 64, ruleset='u' * 64):
    return {'case': name, 'command_trace_hash': trace, 'event_chain_hash': chain,
            'state_hash': state, 'ruleset_hash': ruleset, 'cardpack_hash': 'k' * 64}


def proof(base, source):
    return {'base': {'cases': base}, 'source': {'cases': source}}


class RebaselineSummaryTests(unittest.TestCase):
    def test_a_moved_ruleset_is_reported_as_a_re_recording(self):
        # Adding cards moves the compiled ruleset, so the hashes embedding it
        # move with it while the recorded commands stay identical.
        summary = rebaseline_summary(RECORD, proof(
            [case('one.mtg'), case('two.mtg')],
            [case('one.mtg', chain='C' * 64, state='S' * 64, ruleset='U' * 64),
             case('two.mtg', chain='C' * 64, state='S' * 64, ruleset='U' * 64)]),
            'helper', 'in-tree')
        self.assertTrue(summary['command_traces_equal'])
        self.assertEqual(summary['changed_fields'],
                         {'event_chain_hash': 2, 'ruleset_hash': 2, 'state_hash': 2})
        self.assertEqual([value['case'] for value in summary['cases']], ['one.mtg', 'two.mtg'])
        self.assertEqual(summary['cases'][0]['ruleset_hash'], {'base': 'u' * 64, 'source': 'U' * 64})
        self.assertEqual(summary['cases'][0]['command_trace_hash'], {'base': 't' * 64, 'source': 't' * 64})
        self.assertEqual((summary['helper_sha256'], summary['in_tree_helper_sha256']), ('helper', 'in-tree'))
        self.assertEqual(summary['probes']['base'], 'q' * 64)

    def test_a_moved_command_trace_is_refused_before_review(self):
        with self.assertRaises(ValueError) as raised:
            rebaseline_summary(RECORD, proof(
                [case('one.mtg'), case('two.mtg')],
                [case('one.mtg'), case('two.mtg', trace='T' * 64, state='S' * 64)]),
                'helper', 'in-tree')
        self.assertIn('two.mtg', str(raised.exception))
        self.assertIn('root-cause', str(raised.exception))

    def test_an_unchanged_baseline_reports_no_cases(self):
        summary = rebaseline_summary({**RECORD, 'changed_state_hashes': 0, 'rebaselined_cases': []},
                                     proof([case('one.mtg')], [case('one.mtg')]), 'helper', None)
        self.assertEqual((summary['cases'], summary['changed_fields']), ([], {}))
        self.assertIsNone(summary['in_tree_helper_sha256'])


if __name__ == '__main__':
    unittest.main()
