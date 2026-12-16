// SPDX-License-Identifier: GPL-3.0-or-later
// Replay measured exchanges through the pinned BEST/2 interpreter. This helper
// cannot open a diagnostic port and its send callback only consumes evidence.
'use strict';
const fs = require('node:fs');
const BmwVm = require('./bestvm/index.js').Best2Vm;

function payload(frame, target) {
  const shortLength = frame[0] & 63;
  const start = shortLength ? 3 : 4;
  const end = start + (shortLength || frame[3]);
  if ((frame[0] & 0xc0) !== 0x80 || frame[1] !== target || frame[2] !== 0xf1 ||
      (end !== frame.length && end + 1 !== frame.length) || end <= start) {
    throw Error('Unexpected factory request frame');
  }
  return frame.slice(start, end);
}

function frameReply(target, reply) {
  const prefix = reply.length < 64 ? [128 | reply.length, 241, target] : [128, 241, target, reply.length];
  const frame = [...prefix, ...reply];
  return [...frame, frame.reduce((sum, byte) => (sum + byte) & 255, 0)];
}

function replay(input, job) {
  let consumed = false;
  let initialized = false;
  const vm = new BmwVm(input.bundle.program, {
    tables: input.bundle.tables,
    allowWrites: false,
    maxSteps: 240000,
    send(frame, comm) {
      const request = payload(frame, input.target);
      if (comm?.concept !== 0x10f && comm?.concept !== 0x110) {
        throw Error('Unsupported factory communication concept');
      }
      if (!initialized && request.length === 2 && request[0] === 0x1a && request[1] === 0x80) {
        initialized = true;
        return frameReply(input.target, input.identity);
      }
      if (consumed || request.length !== job.request.length ||
          request.some((value, index) => value !== job.request[index])) {
        throw Error('Factory job requested an exchange outside the recorded procedure');
      }
      consumed = true;
      return frameReply(input.target, job.reply);
    },
  });
  try {
    const rows = vm.run(job.name, job.args || '');
    const ok = consumed && rows.some(row => row.JOB_STATUS === 'OKAY');
    if (!ok) return { error: rows.find(row => row.JOB_STATUS)?.JOB_STATUS || 'Factory job did not complete' };
    const clean = rows.slice(0, 64).map(row => Object.fromEntries(
      Object.entries(row).filter(([key, value]) => /^(STAT_|F_|ANZ_|AVAI_|SCHLUESSEL_|SPEICHER_STATUS$|FAHRZEUGAUFTRAG$|JOB_STATUS$)/.test(key)
        && key.length <= 100 && ((typeof value === 'string' && value.length <= 1024)
          || (typeof value === 'number' && Number.isFinite(value)))).slice(0, 96)));
    return { rows: clean.filter(row => Object.keys(row).length) };
  } catch (error) {
    return { error: String(error.message).slice(0, 512) };
  }
}

try {
  const input = JSON.parse(fs.readFileSync(0, 'utf8'));
  if (!Array.isArray(input.jobs) || input.jobs.length > 25 ||
      !Array.isArray(input.identity) || ![31, 60].includes(input.identity.length)) {
    throw Error('Invalid factory job input');
  }
  process.stdout.write(JSON.stringify(input.jobs.map(job => replay(input, job))));
} catch (error) {
  process.stderr.write(String(error.message).slice(0, 512));
  process.exitCode = 1;
}
