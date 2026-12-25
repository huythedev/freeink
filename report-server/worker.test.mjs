// node --test report-server/worker.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import worker from './worker.js';

async function send(report, { allowed = true, broken = false, method = 'POST', type = 'application/json' } = {}) {
  const sent = [];
  const env = {
    REPORT_TO: 'maintainer@example.com',
    FROM: 'freeink@example.com',
    LIMIT: { limit: async () => ({ success: allowed }) },
    EMAIL: { send: async mail => { if (broken) throw Error('down'); sent.push(mail); } },
  };
  const body = method === 'POST' ? typeof report === 'string' ? report : JSON.stringify(report) : undefined;
  const headers = { 'Content-Type': type, 'User-Agent': 'Browser' };
  const request = new Request('https://example.com/freeink/api/report', { method, headers, body });
  return { status: (await worker.fetch(request, env)).status, mail: sent[0] };
}

test('a report becomes one e-mail to the maintainer', async () => {
  const report = { source: 'app', message: 'Bút không vẽ\nđược', email: 'a@b.vn', version: '1.13.0', system: 'windows', log: 'panicked' };
  const { status, mail } = await send(report);
  assert.equal(status, 204);
  assert.equal(mail.to, 'maintainer@example.com');
  assert.equal(mail.replyTo, 'a@b.vn');
  assert.equal(mail.subject, '[FreeInk 1.13.0] Bút không vẽ được');
  for (const part of Object.values(report)) assert.ok(mail.text.includes(part), part);

  const web = (await send({ message: 'Hi', to: 'other@example.com', version: 'x\r\nBcc: other@example.com' })).mail;
  assert.equal(web.to, 'maintainer@example.com');
  assert.ok(!('replyTo' in web) && !/[\r\n]/.test(web.subject));
  assert.match(web.text, /System: Browser/);
});

test('nothing is sent for anything else', async () => {
  const message = 'Hi';
  const cases = [
    [405, null, { method: 'GET' }],
    [415, { message }, { type: 'text/plain' }],
    [413, { message, log: 'x'.repeat(70_000) }],
    [429, { message }, { allowed: false }],
    [400, 'not JSON'],
    [400, 'null'],
    [400, { message: '  ' }],
    [400, { message, email: 'a@b.vn, c@d.vn' }],
    [204, { message, website: 'https://spam.example' }],
    [502, { message }, { broken: true }],
  ];
  for (const [status, report, how] of cases) {
    const got = await send(report, how);
    assert.equal(got.status, status, JSON.stringify(report)?.slice(0, 60));
    assert.equal(got.mail, undefined);
  }
});
