#!/usr/bin/env python3
"""Unit tests for spikes/spike3-memory/work/extract_offsets.py."""
import importlib.util
from io import StringIO
from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parent / "extract_offsets.py"
spec = importlib.util.spec_from_file_location("spike3_extract_offsets", SCRIPT)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)

SAMPLE_DWARF = """\
 <1><10>: Abbrev Number: 1 (DW_TAG_structure_type)
    <11>   DW_AT_name        : (indirect string, offset: 0x100): runtime.g
    <15>   DW_AT_byte_size   : 384
 <2><20>: Abbrev Number: 2 (DW_TAG_member)
    <21>   DW_AT_name        : (indirect string, offset: 0x110): stack
    <25>   DW_AT_data_member_location: 0
 <2><30>: Abbrev Number: 2 (DW_TAG_member)
    <31>   DW_AT_name        : stackguard0
    <35>   DW_AT_data_member_location: 16
 <2><40>: Abbrev Number: 2 (DW_TAG_member)
    <41>   DW_AT_name        : m
    <45>   DW_AT_data_member_location: 48
 <3><48>: Abbrev Number: 2 (DW_TAG_member)
    <49>   DW_AT_name        : m
    <4d>   DW_AT_data_member_location: 999
 <1><50>: Abbrev Number: 1 (DW_TAG_structure_type)
    <51>   DW_AT_name        : (indirect string, offset: 0x120): runtime.m
    <55>   DW_AT_byte_size   : 800
 <2><60>: Abbrev Number: 2 (DW_TAG_member)
    <61>   DW_AT_name        : g0
    <65>   DW_AT_data_member_location: 0
 <2><70>: Abbrev Number: 2 (DW_TAG_member)
    <71>   DW_AT_name        : curg
    <75>   DW_AT_data_member_location: 192
 <2><80>: Abbrev Number: 2 (DW_TAG_member)
    <81>   DW_AT_name        : id
    <85>   DW_AT_data_member_location: 200
 <2><90>: Abbrev Number: 2 (DW_TAG_member)
    <91>   DW_AT_name        : locks
    <95>   DW_AT_data_member_location: 216
"""


class Spike3ExtractOffsetsTests(unittest.TestCase):
    def test_indirect_names_and_direct_children_only(self):
        dies = mod.parse_dwarf_dies(SAMPLE_DWARF)
        gsize, g = mod.members_of(dies, "runtime.g")
        self.assertEqual(gsize, 384)
        self.assertEqual(g["m"], 48)
        self.assertEqual(g["stack"], 0)
        msize, m = mod.members_of(dies, "runtime.m")
        self.assertEqual(msize, 800)
        self.assertEqual(m["locks"], 216)

    def test_missing_cli_arg_exits_2(self):
        res = subprocess.run([sys.executable, str(SCRIPT)], capture_output=True, text=True)
        self.assertEqual(res.returncode, 2)
        self.assertIn("Usage:", res.stderr)

    def test_missing_readelf_exits_1_cleanly(self):
        with mock.patch.object(mod.subprocess, "run", side_effect=FileNotFoundError("readelf")):
            with self.assertRaises(SystemExit) as ctx:
                mod.main("dummy")
            self.assertEqual(ctx.exception.code, 1)

    def test_m_locks_identifier_has_no_space(self):
        fake = subprocess.CompletedProcess(["readelf"], 0, stdout=SAMPLE_DWARF, stderr="")
        with mock.patch.object(mod.subprocess, "run", return_value=fake):
            buf = StringIO()
            with mock.patch("sys.stdout", buf):
                mod.main("dummy")
            out = buf.getvalue()
            self.assertIn("m_locks", out)
            self.assertNotIn("m locks", out)


if __name__ == "__main__":
    unittest.main()
