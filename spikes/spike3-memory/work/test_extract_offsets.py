#!/usr/bin/env python3
"""Unit tests for spikes/spike3-memory/work/extract_offsets.py."""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

WORK_DIR = Path(__file__).resolve().parent
SCRIPT = WORK_DIR / "extract_offsets.py"
if str(WORK_DIR) not in sys.path:
    sys.path.insert(0, str(WORK_DIR))

import extract_offsets  # noqa: E402


SAMPLE_INDIRECT_AND_HEX_DWARF = """\
 <1><100>: Abbrev Number: 1 (DW_TAG_structure_type)
    <101>   DW_AT_name        : (indirect string, offset: 0x10): runtime.g
    <105>   DW_AT_byte_size   : 0x180
 <2><110>: Abbrev Number: 2 (DW_TAG_member)
    <111>   DW_AT_name        : (indirect string, offset: 0x20): stack
    <115>   DW_AT_data_member_location: 0x0
 <2><120>: Abbrev Number: 2 (DW_TAG_member)
    <121>   DW_AT_name        : (indirect string, offset: 0x30): stackguard0
    <125>   DW_AT_data_member_location: 0x10
 <2><130>: Abbrev Number: 2 (DW_TAG_member)
    <131>   DW_AT_name        : (indirect string, offset: 0x40): m
    <135>   DW_AT_data_member_location: 2 byte block: 23 30 (DW_OP_plus_uconst: 48)
 <1><200>: Abbrev Number: 1 (DW_TAG_structure_type)
    <201>   DW_AT_name        : (indirect string, offset: 0x50): runtime.m
    <205>   DW_AT_byte_size   : 640
 <2><210>: Abbrev Number: 2 (DW_TAG_member)
    <211>   DW_AT_name        : (indirect string, offset: 0x60): g0
    <215>   DW_AT_data_member_location: 0
 <2><220>: Abbrev Number: 2 (DW_TAG_member)
    <221>   DW_AT_name        : (indirect string, offset: 0x70): curg
    <225>   DW_AT_data_member_location: 0xc0
 <2><230>: Abbrev Number: 2 (DW_TAG_member)
    <231>   DW_AT_name        : (indirect string, offset: 0x80): id
    <235>   DW_AT_data_member_location: 48
 <2><240>: Abbrev Number: 2 (DW_TAG_member)
    <241>   DW_AT_name        : (indirect string, offset: 0x90): locks
    <245>   DW_AT_data_member_location: 0x108
"""

SAMPLE_MISSING_FIELD_DWARF = """\
 <1><100>: Abbrev Number: 1 (DW_TAG_structure_type)
    <101>   DW_AT_name        : runtime.g
    <105>   DW_AT_byte_size   : 384
 <2><110>: Abbrev Number: 2 (DW_TAG_member)
    <111>   DW_AT_name        : stack
    <115>   DW_AT_data_member_location: 0
 <1><200>: Abbrev Number: 1 (DW_TAG_structure_type)
    <201>   DW_AT_name        : runtime.m
    <205>   DW_AT_byte_size   : 640
 <2><210>: Abbrev Number: 2 (DW_TAG_member)
    <211>   DW_AT_name        : g0
    <215>   DW_AT_data_member_location: 0
"""


class ExtractOffsetsTests(unittest.TestCase):
    def test_cli_missing_args_exits_2_with_usage(self) -> None:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 2)
        self.assertIn("Usage:", proc.stderr)

    def test_cli_extra_args_exits_2_with_usage(self) -> None:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "a", "b"],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 2)
        self.assertIn("Usage:", proc.stderr)

    def test_parses_indirect_strings_hex_and_dw_op_plus_uconst(self) -> None:
        fake_res = subprocess.CompletedProcess(
            args=["readelf"],
            returncode=0,
            stdout=SAMPLE_INDIRECT_AND_HEX_DWARF,
            stderr="",
        )
        with mock.patch.object(extract_offsets.subprocess, "run", return_value=fake_res):
            out_lines: list[str] = []
            with mock.patch("builtins.print", side_effect=lambda *a, **k: out_lines.append(" ".join(map(str, a)))):
                rc = extract_offsets.main("fake.bin")
        self.assertEqual(rc, 0)
        text = "\n".join(out_lines)
        self.assertIn("runtime.g size=384", text)
        self.assertIn("runtime.m size=640", text)
        self.assertIn("g_m              = 48", text)
        self.assertIn("g_stackguard0    = 16", text)
        self.assertIn("g_stack_lo       = 0", text)
        self.assertIn("g_stack_hi       = 8", text)
        self.assertIn("m_g0             = 0", text)
        self.assertIn("m_curg           = 192", text)
        self.assertIn("m_id             = 48", text)
        self.assertIn("m_locks          = 264", text)

    def test_readelf_nonzero_exit_fails_closed(self) -> None:
        fake_res = subprocess.CompletedProcess(
            args=["readelf"],
            returncode=1,
            stdout="",
            stderr="readelf: Error: 'missing.bin': No such file",
        )
        with mock.patch.object(extract_offsets.subprocess, "run", return_value=fake_res):
            with self.assertRaises(SystemExit) as ctx:
                extract_offsets.main("missing.bin")
        self.assertEqual(ctx.exception.code, 1)

    def test_missing_readelf_binary_fails_closed(self) -> None:
        with mock.patch.object(extract_offsets.subprocess, "run", side_effect=FileNotFoundError("readelf")):
            with self.assertRaises(SystemExit) as ctx:
                extract_offsets.main("fake.bin")
        self.assertEqual(ctx.exception.code, 1)

    def test_missing_required_fields_fails_closed(self) -> None:
        fake_res = subprocess.CompletedProcess(
            args=["readelf"],
            returncode=0,
            stdout=SAMPLE_MISSING_FIELD_DWARF,
            stderr="",
        )
        with mock.patch.object(extract_offsets.subprocess, "run", return_value=fake_res):
            with self.assertRaises(SystemExit) as ctx:
                extract_offsets.main("fake.bin")
        self.assertEqual(ctx.exception.code, 1)


if __name__ == "__main__":
    unittest.main()
