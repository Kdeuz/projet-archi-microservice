import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bestOffset, latencyMs } from './probe.ts';

test('bestOffset : plus court aller-retour', () => {
  assert.equal(bestOffset([{ rtt: 80, offset: 10 }, { rtt: 20, offset: 3 }, { rtt: 50, offset: 7 }]), 3);
});

test('latencyMs : heure corrigée − created_at', () => {
  const created = '2026-12-14T10:00:00.000Z';
  const now = Date.parse(created) + 100;
  assert.equal(latencyMs(created, now, 0), 100);
  assert.equal(latencyMs(created, now, -30), 70);
});

import { mock } from 'node:test';
import { setFetch } from './api.ts';
import { startProbe } from './probe.ts';

class FakeWS {
  static OPEN = 1;
  static last: FakeWS;
  readyState = 1;
  onmessage: ((e: { data: string }) => void) | null = null;
  onclose = null;
  onerror = null;
  constructor() {
    FakeWS.last = this;
  }
  send() {}
  close() {}
}

const flush = () => new Promise<void>((r) => setImmediate(r));

test('startProbe : un sur dix, jamais les siens, 50 au plus, un POST par minute, échec silencieux', async () => {
  const g = globalThis as Record<string, unknown>;
  const saved = { WebSocket: g.WebSocket, location: g.location, window: g.window };
  g.WebSocket = FakeWS;
  g.location = { protocol: 'http:', host: 'x' };
  g.window = { addEventListener() {}, removeEventListener() {} };
  mock.timers.enable({ apis: ['setInterval'] });
  const posts: { message_id: string }[][] = [];
  let fail = false;
  setFetch(async (url, init) => {
    if (String(url).endsWith('/clock')) return new Response(JSON.stringify({ now: new Date().toISOString() }));
    posts.push(JSON.parse(String(init?.body)).samples);
    return fail ? new Response('{}', { status: 429 }) : new Response(null, { status: 204 });
  });
  const { startLive } = await import('./live.ts');
  const stopLive = startLive();
  const stop = startProbe('me');
  const emit = (type: string, data: unknown) => FakeWS.last.onmessage!({ data: JSON.stringify({ type, data }) });
  const created = (i: number, author: string) =>
    emit('message.created', { message: { id: `m${i}`, author_id: author, created_at: new Date().toISOString() } });
  try {
    for (let i = 0; i < 20; i++) created(i, 'other'); // avant la mesure : rien
    mock.timers.tick(60_000);
    await flush();
    assert.equal(posts.length, 0);

    emit('presence.self', {});
    await flush();
    for (let i = 0; i < 30; i++) {
      created(i, 'other');
      if (i % 3 === 0) created(100 + i, 'me'); // 10 messages à soi entremêlés : jamais retenus
    }
    mock.timers.tick(60_000);
    await flush();
    assert.equal(posts.length, 1);
    assert.equal(posts[0].length, 3); // 30 d'autrui : exactement 3
    assert.ok(posts[0].every((s) => Number(s.message_id.slice(1)) < 100));

    for (let i = 0; i < 600; i++) created(i, 'other'); // 60 retenus : plafond de 50
    mock.timers.tick(60_000);
    await flush();
    assert.equal(posts.length, 2);
    assert.equal(posts[1].length, 50);

    mock.timers.tick(60_000); // file vide : pas de POST
    await flush();
    assert.equal(posts.length, 2);

    fail = true; // 429 : lot abandonné sans erreur
    for (let i = 0; i < 10; i++) created(i, 'other');
    mock.timers.tick(60_000);
    await flush();
    assert.equal(posts.length, 3);
    assert.equal(posts[2].length, 1); // 10 d'autrui : un seul, même sur un 429
  } finally {
    stop();
    stopLive();
    mock.timers.reset();
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete g[k];
      else g[k] = v;
    }
  }
});
