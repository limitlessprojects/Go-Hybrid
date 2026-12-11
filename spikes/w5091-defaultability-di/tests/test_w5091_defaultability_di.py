"""Tests for the W-5091 defaultability and definite-initialization spike."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from defaultability_di import (  # noqa: E402
    DefiniteInitializationAnalyzer,
    array_ty,
    assign,
    channel_ty,
    decl,
    defaultability_cases,
    demonstrate_mutations,
    exhaustive_oracle,
    if_,
    interface_ty,
    is_defaultable,
    load_bearing_fixtures,
    map_ty,
    run_differential,
    use,
    validate_live_go,
    while_,
)


class TestW5091Defaultability(unittest.TestCase):
    def test_01_defaultability_table(self) -> None:
        failures = []
        for name, expected, ty, definitions in defaultability_cases():
            actual = is_defaultable(ty, definitions)
            if actual != expected:
                failures.append((name, expected, actual))
        self.assertEqual(failures, [])

    def test_02_channel_policy_is_explicit(self) -> None:
        self.assertTrue(is_defaultable(channel_ty(), chan_defaultable=True))
        self.assertFalse(is_defaultable(channel_ty(), chan_defaultable=False))

    def test_03_defaultable_constructor_terminates_recursive_type(self) -> None:
        from defaultability_di import named_ty, option_ty, struct_ty

        definitions = {"node": struct_ty({"next": option_ty(named_ty("node"))})}
        self.assertTrue(is_defaultable(named_ty("node"), definitions))


class TestW5091DefiniteInitialization(unittest.TestCase):
    def test_04_load_bearing_flow_fixtures(self) -> None:
        types = {"m": map_ty()}
        failures = []
        for name, program, expected in load_bearing_fixtures():
            actual = DefiniteInitializationAnalyzer(types).analyze(program).accepted
            if actual != expected:
                failures.append((name, expected, actual))
        self.assertEqual(failures, [])

    def test_05_exhaustive_oracle_agrees_on_branch_and_zero_trip_loop(self) -> None:
        types = {"m": map_ty()}
        conditional = [decl("m", map_ty()), if_(0, [assign("m")], []), use("m")]
        both = [decl("m", map_ty()), if_(0, [assign("m")], [assign("m")]), use("m")]
        loop = [decl("m", map_ty()), while_(0, [assign("m")]), use("m")]

        self.assertFalse(DefiniteInitializationAnalyzer(types).analyze(conditional).accepted)
        self.assertFalse(exhaustive_oracle(conditional, types).accepted)
        self.assertTrue(DefiniteInitializationAnalyzer(types).analyze(both).accepted)
        self.assertTrue(exhaustive_oracle(both, types).accepted)
        self.assertFalse(DefiniteInitializationAnalyzer(types).analyze(loop).accepted)
        self.assertFalse(exhaustive_oracle(loop, types).accepted)

    def test_06_nondefaultable_declaration_can_be_initialized_on_every_path(self) -> None:
        program = [
            decl("m", map_ty()),
            if_(0, [assign("m")], [assign("m")]),
            use("m"),
        ]
        result = DefiniteInitializationAnalyzer({"m": map_ty()}).analyze(program)
        self.assertTrue(result.accepted, result.diagnostics)

    def test_07_defaultable_types_need_no_explicit_initializer(self) -> None:
        types = {"n": array_ty(0, map_ty()), "i": interface_ty()}
        accepted = DefiniteInitializationAnalyzer(types).analyze(
            [decl("n", array_ty(0, map_ty())), use("n")]
        )
        rejected = DefiniteInitializationAnalyzer(types).analyze(
            [decl("i", interface_ty()), use("i")]
        )
        self.assertTrue(accepted.accepted, accepted.diagnostics)
        self.assertFalse(rejected.accepted)

    def test_08_mutations_kill_three_load_bearing_rules(self) -> None:
        self.assertEqual(
            demonstrate_mutations(),
            {
                "branch_join": "KILLED",
                "loop_fixed_point": "KILLED",
                "use_before_init": "KILLED",
            },
        )


class TestW5091GeneratedCorpus(unittest.TestCase):
    def test_09_ten_thousand_programs_agree_with_path_oracle(self) -> None:
        report = run_differential(10_000, seed=5091)
        self.assertEqual(report.unsound_accepts, 0)
        self.assertLessEqual(report.false_rejects / report.cases, 0.05)
        self.assertEqual(report.checker_accepts, report.oracle_accepts)
        self.assertEqual(report.both_accept + report.both_reject, report.cases)
        self.assertGreater(report.oracle_paths, 100_000)

    def test_10_live_go_executes_sampled_accepted_programs_without_nil_map_panics(self) -> None:
        report = validate_live_go(10_000, seed=5091, sample=60)
        self.assertIn(report.status, {"PASS", "SKIP"})
        if report.status == "PASS":
            self.assertEqual(report.programs, 60)
            self.assertIn("live-go cases=", report.stdout)


if __name__ == "__main__":
    unittest.main()
