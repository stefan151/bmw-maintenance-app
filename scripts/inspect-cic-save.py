#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Statically inspect two CICR jobs. Never execute BEST bytecode or open I/O.

Original Python implementation, using the BEST file/operand format described
by lpcvoid's GPL-3.0 bmw-better-vm (2020), commit
7b1fe6a957f8d41dcb53e505b8180477c7f4c4d5, bmwPRGReader.cpp and
bmwBESTVirtualMachineReloaded.cpp. No BMW file is redistributed with this tool.
"""
from pathlib import Path
import argparse
import hashlib
import json
import struct

JOBS = ('STEUERN_CODIERUNG_MASTER_BEREICH', 'STEUERN_CODIERUNG_REFERENZ_CRC')
EXPECTED_SHA256 = 'd52a4b3e41f33af822ccd017cf1eb6792c98d518719b7ebea620ad9d12a6ea0a'


def inspect(path: Path) -> dict:
    if path.stat().st_size > 16 * 1024 * 1024:
        raise ValueError('PRG exceeds analysis size limit')
    data = path.read_bytes()
    if not data.startswith(b'@EDIABAS OBJECT\0'):
        raise ValueError('Not an EDIABAS object')

    def span(offset, length):
        if offset < 0 or length < 0 or offset + length > len(data):
            raise ValueError('Truncated or out-of-range PRG data')
        return data[offset:offset + length]

    def u32(offset):
        return struct.unpack('<I', span(offset, 4))[0]

    def decode(offset, length):
        return bytes(x ^ 0xF7 for x in span(offset, length))

    table = u32(0x88)
    count = u32(table)
    if not 1 <= count <= 4096:
        raise ValueError('Invalid job count')
    entries = []
    for n in range(count):
        entry = decode(table + 4 + n * 0x44, 0x44)
        name = entry[:0x40].split(b'\0', 1)[0].decode('ascii')
        entries.append((name, struct.unpack_from('<I', entry, 0x40)[0]))
    if len({name for name, _ in entries}) != count:
        raise ValueError('Duplicate job names')
    results = []
    bodies = []
    for name in JOBS:
        start = next((o for n, o in entries if n == name), None)
        if start is None:
            raise ValueError('Missing ' + name)
        end = min((o for _, o in entries if o > start), default=u32(0x78))
        code = decode(start, end - start)
        if not code.endswith(b'\x1D\0\x1D\0'):
            raise ValueError('Expected terminal EOJ pair')
        ptr = 0
        instructions = []
        strings = []
        branches = []

        def take(n):
            nonlocal ptr
            if n < 0 or n > 8192 or ptr + n > len(code):
                raise ValueError('Invalid instruction operand')
            value = code[ptr:ptr + n]
            ptr += n
            return value

        def operand(mode):
            if mode == 0:
                return None
            if mode <= 4:
                return take(1)
            if mode <= 7:
                return int.from_bytes(take({5: 1, 6: 2, 7: 4}[mode]), 'little', signed=mode == 7)
            if mode == 8:
                length = int.from_bytes(take(2), 'little')
                value = take(length)
                strings.append(value)
                return value
            return take({9: 3, 10: 2, 11: 4, 12: 5, 13: 4, 14: 4, 15: 3}[mode])

        while ptr < len(code):
            at = ptr
            opcode, modes = take(2)
            if opcode > 0xB7:
                raise ValueError('Unknown instruction opcode')
            lhs = operand(modes >> 4)
            operand(modes & 15)
            instructions.append((at, opcode))
            if (opcode in range(0x0B, 0x16) or opcode in [0x47, 0x48] or opcode in range(0x5A, 0x60)) and modes >> 4 == 7:
                branches.append(ptr + lhs)
        addresses = {at for at, _ in instructions}
        if any(target not in addresses for target in branches):
            raise ValueError('A branch does not land on an instruction boundary')
        wire = [op for _, op in instructions if op in [0x26, 0x27, 0x2A, 0x2B, 0x2C, 0x70, 0x74, 0x75, 0x84, 0x85, 0xAF, 0xB3, 0xB4]]
        frames = [s for s in strings if s.startswith(b'\x82\x63\xF1')]
        if wire != [0x2A] or len(frames) != 1 or len(frames[0]) != 5:
            raise ValueError('This is not the reviewed single-request job shape')
        bodies.append(code)
        results.append({'job': name, 'file_offset': hex(start), 'bytes': len(code),
                        'job_sha256': hashlib.sha256(code).hexdigest(),
                        'instruction_count': len(instructions), 'xsend_count': 1,
                        'request_without_checksum': frames[0].hex(' ').upper(),
                        'target': '63', 'payload': frames[0][3:].hex(' ').upper(),
                        'contains_okay_result': b'OKAY\0' in strings})
    differences = [n for n, (a, b) in enumerate(zip(*bodies)) if a != b]
    if len(bodies[0]) != len(bodies[1]) or differences != [0x19]:
        raise ValueError('Save jobs differ beyond their single local identifier')
    if [r['payload'] for r in results] != ['31 62', '31 63']:
        raise ValueError('Different save request definitions; manual analysis required')
    return {'sha256': hashlib.sha256(data).hexdigest(), 'file_bytes': len(data),
            'matches_reviewed_file': hashlib.sha256(data).hexdigest() == EXPECTED_SHA256,
            'job_count': count, 'jobs': results, 'job_difference_offset': '0x19',
            'static_analysis_only': True, 'vehicle_io': False}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('prg', type=Path)
    args = parser.parse_args()
    print(json.dumps(inspect(args.prg), indent=2))
