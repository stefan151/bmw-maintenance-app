#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Offline, static catalogue of owner-supplied EDIABAS PRG definitions.

Does not execute jobs, load EDIABAS, or communicate with a vehicle. PRG files
are not part of this project. File/operand format provenance: lpcvoid's
GPL-3.0 bmw-better-vm, commit 7b1fe6a957f8d41dcb53e505b8180477c7f4c4d5.
Output is an inspection aid, never permission to enable a diagnostic job.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct


class Definition:
    def __init__(self, path):
        self.path = Path(path)
        if self.path.stat().st_size > 16 * 1024 * 1024:
            raise ValueError('PRG exceeds 16 MiB inspection limit')
        self.data = self.path.read_bytes()
        if not self.data.startswith(b'@EDIABAS OBJECT\0'):
            raise ValueError('Not an EDIABAS object')
        table = self.u32(0x88)
        count = self.u32(table)
        if not 1 <= count <= 4096:
            raise ValueError('Invalid job count')
        self.jobs = {}
        for n in range(count):
            entry = self.dec(table + 4 + n * 68, 68)
            name = entry[:64].split(b'\0', 1)[0].decode('ascii')
            offset = struct.unpack_from('<I', entry, 64)[0]
            if not name or name in self.jobs or offset >= len(self.data):
                raise ValueError('Invalid/duplicate job entry')
            self.jobs[name] = offset

    def span(self, offset, length):
        if offset < 0 or length < 0 or offset + length > len(self.data):
            raise ValueError('Out-of-range PRG data')
        return self.data[offset:offset + length]

    def u32(self, offset):
        return struct.unpack('<I', self.span(offset, 4))[0]

    def dec(self, offset, length):
        return bytes(x ^ 0xF7 for x in self.span(offset, length))

    def job(self, name):
        start = self.jobs[name]
        end = min((o for o in self.jobs.values() if o > start), default=self.u32(0x78))
        body = self.dec(start, end - start)
        if not body.endswith(b'\x1D\0\x1D\0'):
            raise ValueError('Expected terminal EOJ pair')
        ptr, instructions, branches = 0, [], []

        def take(n):
            nonlocal ptr
            if n < 0 or n > 8192 or ptr + n > len(body):
                raise ValueError('Invalid operand')
            b = body[ptr:ptr+n]
            ptr += n
            return b

        def operand(mode):
            if mode == 0:
                return None
            if mode < 5:
                return take(1)
            if mode < 8:
                return int.from_bytes(take({5: 1, 6: 2, 7: 4}[mode]), 'little', signed=mode == 7)
            if mode == 8:
                return take(int.from_bytes(take(2), 'little'))
            return take({9: 3, 10: 2, 11: 4, 12: 5, 13: 4, 14: 4, 15: 3}[mode])

        while ptr < len(body):
            at = ptr
            op, modes = take(2)
            if op > 0xB7:
                raise ValueError('Unknown opcode')
            lhs, rhs = operand(modes >> 4), operand(modes & 15)
            instructions.append((at, op, modes, lhs, rhs))
            if (op in range(0x0B, 0x16) or op in [0x47, 0x48] or op in range(0x5A, 0x60)) and modes >> 4 == 7:
                branches.append(ptr + lhs)
        addresses = {i[0] for i in instructions}
        if any(t not in addresses for t in branches):
            raise ValueError('Invalid branch destination')
        return body, instructions

    def tables(self, names):
        table = self.u32(0x84)
        count = int.from_bytes(self.dec(table, 4), 'little')
        if count > 4096:
            raise ValueError('Invalid table count')
        out = {}
        for n in range(count):
            entry = self.dec(table + 4 + n * 80, 80)
            name = entry[:64].split(b'\0', 1)[0].decode('ascii')
            if name.upper() not in {x.upper() for x in names}:
                continue
            pos, _, cols, rows = struct.unpack_from('<IIII', entry, 64)
            if not 0 < cols <= 128 or rows * cols > 100000:
                raise ValueError('Invalid table dimensions')

            def string():
                nonlocal pos
                end = self.data.find(b'\xF7', pos, min(len(self.data), pos+8192))
                if end < 0:
                    raise ValueError('Unterminated table cell')
                value = self.dec(pos, end-pos).decode('latin1')
                pos = end + 1
                return value

            head = [string() for _ in range(cols)]
            out[name] = {'head': head, 'rows': [dict(zip(head, [string() for _ in head])) for _ in range(rows)]}
        return out

    def catalogue(self):
        return {'file': self.path.name, 'bytes': len(self.data),
                'sha256': hashlib.sha256(self.data).hexdigest(),
                'jobs': [{'name': n, 'offset': hex(o)} for n, o in self.jobs.items()],
                'static_analysis_only': True, 'vehicle_io': False,
                'note': 'Job names alone do not establish safety, applicability or protocol semantics.'}


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('path', type=Path, help='A PRG file or local diagnostic-data directory')
    p.add_argument('--output', type=Path, required=True, help='Local JSON catalogue destination')
    a = p.parse_args()
    if not a.path.exists():
        p.error('Choose an existing PRG file or local definition directory')
    if a.output.suffix.lower() != '.json' or a.output.exists():
        p.error('Choose a new .json output file; existing files and PRG inputs are never overwritten')
    paths = sorted(a.path.rglob('*')) if a.path.is_dir() else [a.path]
    records = []
    for path in paths:
        if path.is_file() and path.suffix.lower() == '.prg':
            try:
                record=Definition(path).catalogue()
            except (ValueError, OSError, UnicodeError, struct.error) as e:
                record={'file': path.name, 'error': str(e)}
            record['relative_path']=path.relative_to(a.path if a.path.is_dir() else a.path.parent).as_posix()
            records.append(record)
    with a.output.open('x', encoding='utf-8') as f:
        f.write(json.dumps({'format':'x5-definition-catalogue-v2','root':str(a.path.resolve()),
                            'definitions': records, 'vehicle_io': False}, indent=2))
    print(f'Inspected {len(records)} definitions; wrote {a.output}')
