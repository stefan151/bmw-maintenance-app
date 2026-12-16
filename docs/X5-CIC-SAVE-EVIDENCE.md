# CICR coding-save evidence

## Input and method

The owner supplied `CICR.PRG`, 2,050,999 bytes, SHA-256
`d52a4b3e41f33af822ccd017cf1eb6792c98d518719b7ebea620ad9d12a6ea0a`.
It contains 343 jobs. Analysis was entirely offline: no BEST job was executed,
no serial port was opened and no BMW executable package was downloaded.
The original PRG and full disassembly are not bundled or redistributed.

An original Python static reader (`scripts/inspect-cic-save.py`) uses the
BEST object/operand format described in lpcvoid's GPL-3.0 `bmw-better-vm`,
commit `7b1fe6a957f8d41dcb53e505b8180477c7f4c4d5`:
https://github.com/lpcvoid/bmw-better-vm
It checks object offsets, instruction boundaries, relative branches, terminal
EOJ pairs, the single transport-send instruction and the request literal.
Three tests use synthetic objects, not bundled BMW data.

## Extracted facts

| Job | File offset | Bytes | Request before checksum | Payload |
| --- | --- | --- | --- | --- |
| STEUERN_CODIERUNG_MASTER_BEREICH | 0xC8624 | 1029 | 82 63 F1 31 62 | 31 62 |
| STEUERN_CODIERUNG_REFERENZ_CRC | 0xC8A29 | 1029 | 82 63 F1 31 63 | 31 63 |

Each job contains 162 instructions and exactly one `xsend` site. The bodies
are identical except byte 0x19, the local routine identifier (62 versus 63).
Decrypted job hashes:

- Master: `bfc7a2711224d14a76bc56d3e1b57acf2b291b8fea95dd4ce692055618e1d17c`
- CRC: `ee3a5e1e06d146188207db81b0c35543d04211f98fcdb0d551c424a993e1c4f5`

Their comments describe copying working coding into protected master coding,
then calculating/storing its reference CRC. The public job reference agrees:
https://github.com/emdzej/ediabasx-docs-sgbd/blob/b644de8fbfbb4b207f57794e3c7894dc1dc58627/docs/sgbd/CICR.md

The reviewed code validates complete BMW-FAST frame length, handles negative
responses through JobResult and accepts the positive service ID, 31+40=71,
before returning OKAY. It does not decode a separate result/status byte, poll
another completion routine, perform SecurityAccess or reset the head unit.
The app follows that positive-SID test and retains the complete raw reply;
it does not invent a zero-result byte or a stronger completion claim.
The source job has limited busy retries for NRC 21/23. This application sends
each state-changing request once and stops on rejection or uncertainty.
Existing receive-only response-pending handling stays bounded to five seconds.

## App workflow and boundaries

1. Require live CICR/C1A identity, German slot/master bytes and reviewed coding
   matching the reference. Save and flush a new coding snapshot/checksum.
2. Require explicit review and external-power acknowledgement. Recheck live
   identity, engine off, speed zero, supported voltage readings and all blocks.
3. Journal intent before a necessary one-byte working-block change. Require
   exact acknowledgement and all five reviewed blocks on read-back.
4. Before EACH save, re-identify and recheck vehicle state, voltage and every
   captured block. Journal that stage's intent before transmitting it.
5. Send master copy, require its positive reply, then send reference CRC only
   after another successful check. Require its positive reply and final reads.
6. Record `save_acknowledged_read_back`. Actual persistence must still be
   checked after the owner's normal vehicle shutdown/startup. No automatic
   vehicle reboot, reset, retries or rollback are performed.

The ordinary request allowlist still rejects all routine commands. A separate
private capability allows ONLY these two fixed requests at address 63. The
physical transport checks its own fresh identity and five-block observations.
CRC additionally requires the same transport's positive master-copy receipt
for the same one-use workflow. Capabilities expire and cannot be replayed.

Saving acts on the coding storage domain, not only the language byte. The
app refuses differences beyond its reviewed configuration in the five captured
blocks. Those blocks remain a bounded reference set, not a certified complete
master-memory dump. No general coding editor, raw routine, flashing, VIN write,
unlock, actuator test, fault clear or VTG reset is exposed.

`Prepare save existing English` requires the original German backup and exact
current English-only difference; it omits the working-block rewrite. Restore
also saves master/CRC when the original working bytes are already present,
because matching working bytes alone do not establish master storage state.
Every original backup remains untouched. Firmware/system recovery is absent.

## Limits of validation

The simulator explicitly models working versus saved coding and power cycles.
It demonstrates the old omission and tests the new sequence, restoration and
failure boundaries. Its failure/recovery behavior is synthetic; it does not
prove physical CIC behavior or guarantee recovery after a power interruption.
Physical verification requires a normal shutdown and startup check.
