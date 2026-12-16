import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { JSDOM } from 'jsdom';

test('workshop reads remain separate from reviewed battery registration', async () => {
  const html = fs.readFileSync(new URL('../x5-ui/index.html', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { url: 'http://localhost/', pretendToBeVisual: true });
  globalThis.window = dom.window;
  globalThis.document = dom.window.document;
  globalThis.requestAnimationFrame = () => 0;
  const now = Date.now();
  const session = { id: '21-1', mode: 'simulator', started_at_ms: now, updated_at_ms: now,
    modules: [], identities: [], module_details: [], samples: [], traffic: [] };
  const snapshot = { connection: 'connected', session, supported_pids: [] };
  const history = { odometer_km: 210500, registrations_km: [175000, 105000, 0, 0, 0], raw: '62 40 22' };
  let sent = 0;
  window.__TAURI__ = { core: { invoke: async (name, args) => {
    if (name === 'x5_ports') return [];
    if (name === 'x5_snapshot') return structuredClone(snapshot);
    if (name === 'x5_workshop_read') {
      session.workshop = { at_ms: now, battery: history, cbs_error: 'Incomplete CBS response' };
      return structuredClone(snapshot);
    }
    if (name === 'x5_prepare_battery') {
      snapshot.battery_plan = { id: '21-2', before: history, confirmation: 'REGISTER SAME SPEC BATTERY',
        expires_at_ms: now + 120000, ecu_supply_v: 14, evidence_path: 'before.json' };
      return structuredClone(snapshot);
    }
    if (name === 'x5_apply_battery') {
      assert.deepEqual(args, { id: '21-2', confirmation: 'REGISTER SAME SPEC BATTERY', replacementConfirmed: true });
      sent++;
      snapshot.battery_plan = null;
      session.battery_actions = [{ at_ms: now, status: 'verified_history', before: history,
        after: { ...history, registrations_km: [210500, 175000, 105000, 0, 0] },
        message: 'Replacement recorded in DDE', evidence_path: 'before.json' }];
      return structuredClone(snapshot);
    }
    throw Error(`Unexpected command ${name}`);
  } } };
  const click = async label => {
    const button = [...document.querySelectorAll('button')].find(b => b.textContent === label);
    assert.ok(button && !button.disabled, label);
    button.click();
    for (let i = 0; i < 10; i++) await new Promise(resolve => setImmediate(resolve));
  };
  try {
    await (await import('../x5-ui/app.mjs?workshop-battery')).ready;
    document.querySelector('[data-page="workshop"]').click();
    await click('Read battery and CBS evidence');
    assert.equal(sent, 0);
    assert.match(document.body.textContent, /Incomplete CBS response/);
    await click('Prepare battery registration');
    const apply = document.querySelector('[data-battery-apply]');
    assert.ok(apply.disabled);
    const input = document.querySelector('[aria-label="Battery registration confirmation"]');
    const check = document.querySelector('[aria-label="Same-spec replacement and parked power conditions"]');
    input.value = 'REGISTER SAME SPEC BATTERY';
    input.dispatchEvent(new window.Event('input'));
    assert.ok(apply.disabled);
    check.checked = true;
    check.dispatchEvent(new window.Event('change'));
    await click('Register reviewed battery replacement');
    assert.equal(sent, 1);
    assert.match(document.body.textContent, /Replacement recorded in DDE/);
    assert.ok(document.querySelector('[data-battery-prepare]').disabled);
  } finally {
    dom.window.close();
    delete globalThis.window;
    delete globalThis.document;
    delete globalThis.requestAnimationFrame;
  }
});
