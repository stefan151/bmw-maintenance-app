# SPDX-License-Identifier: GPL-3.0-or-later
"""Synthetic BEST objects only; no BMW driver, interpreter or vehicle I/O."""
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('inspect_cic_save', Path(__file__).with_name('inspect-cic-save.py'))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def object_bytes():
    def job(rid):
        prefix = bytes.fromhex('01 10 1D 00 11 1D 1F 1E 70 01 00 00 00 01 10 1D')
        return prefix + bytes([0, 0x18, 0x1D, 5, 0, 0x82, 0x63, 0xF1, 0x31, rid]) + bytes.fromhex('2A 11 1E 1F 00 18 1D 05 00') + b'OKAY\0' + bytes.fromhex('1D 00 1D 00')
    bodies = [job(0x62), job(0x63)]
    data = bytearray(0x100 + 4 + 2 * 0x44)
    data[:16] = b'@EDIABAS OBJECT\0'
    struct.pack_into('<I', data, 0x88, 0x100)
    struct.pack_into('<I', data, 0x100, 2)
    offset = 0xA0
    for n, (name, body) in enumerate(zip(module.JOBS, bodies)):
        entry = name.encode().ljust(64, b'\0') + struct.pack('<I', offset)
        data[0x104 + n * 68:0x104 + (n + 1) * 68] = bytes(b ^ 0xF7 for b in entry)
        data[offset:offset + len(body)] = bytes(b ^ 0xF7 for b in body)
        offset += len(body)
    struct.pack_into('<I', data, 0x78, offset)
    return data


class InspectTests(unittest.TestCase):
    def inspect(self, data):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory, 'synthetic.prg')
            path.write_bytes(data)
            return module.inspect(path)

    def test_static_request_extraction(self):
        result = self.inspect(object_bytes())
        self.assertEqual([j['payload'] for j in result['jobs']], ['31 62', '31 63'])
        self.assertTrue(result['static_analysis_only'])
        self.assertFalse(result['matches_reviewed_file'])
        self.assertFalse(result['vehicle_io'])

    def test_truncated_and_invalid_offsets_are_rejected(self):
        for length in [0, 15, 140, 260]:
            with self.assertRaises((ValueError, UnicodeError)):
                self.inspect(object_bytes()[:length])
        data = object_bytes()
        struct.pack_into('<I', data, 0x88, 0xFFFFFF00)
        with self.assertRaises(ValueError):
            self.inspect(data)

    def test_other_routine_bytes_are_not_a_supported_profile(self):
        data = object_bytes()
        data[0xA0 + 0x19] ^= 1
        with self.assertRaises(ValueError):
            self.inspect(data)


if __name__ == '__main__':
    unittest.main()
