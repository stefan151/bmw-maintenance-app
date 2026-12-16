# SPDX-License-Identifier: GPL-3.0-or-later
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

s = importlib.util.spec_from_file_location('reader', Path(__file__).with_name('inspect-bmw-definitions.py'))
m = importlib.util.module_from_spec(s)
s.loader.exec_module(m)


def sample():
    b = bytearray(0x400)
    b[:16] = b'@EDIABAS OBJECT\0\0'
    struct.pack_into('<I', b, 0x78, 0x124)
    struct.pack_into('<I', b, 0x88, 0x180)
    struct.pack_into('<I', b, 0x180, 1)
    entry = bytearray(68)
    entry[:5] = b'TEST\0'
    struct.pack_into('<I', entry, 64, 0x120)
    b[0x184:0x1C8] = bytes(v ^ 0xF7 for v in entry)
    b[0x120:0x124] = bytes(v ^ 0xF7 for v in b'\x1D\0\x1D\0')
    struct.pack_into('<I', b, 0x84, 0x200)
    b[0x200:0x204] = bytes(v ^ 0xF7 for v in struct.pack('<I', 1))
    entry = bytearray(80)
    entry[:4] = b'TAB\0'
    struct.pack_into('<IIII', entry, 64, 0x280, 0, 2, 2)
    b[0x204:0x254] = bytes(v ^ 0xF7 for v in entry)
    cells = b'ID\0VALUE\01\0one\02\0two\0'
    # Use individual cells so Python's octal escape rules cannot hide NULs.
    cells = b'\0'.join([b'ID', b'VALUE', b'1', b'one', b'2', b'two']) + b'\0'
    b[0x280:0x280+len(cells)] = bytes(v ^ 0xF7 for v in cells)
    return b


class ReaderTests(unittest.TestCase):
    def read(self, b):
        path = Path(self.tmp.name) / 'fixture.prg'
        path.write_bytes(b)
        return m.Definition(path)

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='x5-static-reader-')

    def tearDown(self):
        self.tmp.cleanup()

    def test_static_catalogue_jobs_and_tables_without_execution(self):
        d = self.read(sample())
        self.assertFalse(d.catalogue()['vehicle_io'])
        self.assertEqual(d.catalogue()['jobs'], [{'name': 'TEST', 'offset': '0x120'}])
        body, instructions = d.job('TEST')
        self.assertEqual(body, b'\x1D\0\x1D\0')
        self.assertEqual(len(instructions), 2)
        self.assertEqual(d.tables(['tab'])['TAB']['rows'], [{'ID': '1', 'VALUE': 'one'}, {'ID': '2', 'VALUE': 'two'}])

    def test_truncation_and_oversized_counts_rejected(self):
        for size in [0, 15, 100, 0x1A0]:
            with self.assertRaises((ValueError, UnicodeError)):
                self.read(sample()[:size])
        b = sample()
        struct.pack_into('<I', b, 0x180, 0xFFFFFFFF)
        with self.assertRaises(ValueError):
            self.read(b)
        b = sample()
        b[0x200:0x204] = bytes(v ^ 0xF7 for v in struct.pack('<I', 1000000))
        with self.assertRaises(ValueError):
            self.read(b).tables(['TAB'])

    def test_unterminated_strings_and_invalid_operands_rejected(self):
        b = sample()
        b[0x280:] = b'\0' * (len(b)-0x280)
        with self.assertRaises(ValueError):
            self.read(b).tables(['TAB'])
        b = sample()
        b[0x120:0x124] = bytes(v ^ 0xF7 for v in [0, 0x88, 0xFF, 0x7F])
        with self.assertRaises(ValueError):
            self.read(b).job('TEST')


if __name__ == '__main__':
    unittest.main()
