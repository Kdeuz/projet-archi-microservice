import { test } from 'node:test';
import assert from 'node:assert/strict';
import { backoff, closeAction } from './live.ts';

test('closeAction', () => {
  assert.equal(closeAction(4003), 'login');
  for (const c of [4001, 1013, 1006, 1000]) assert.equal(closeAction(c), 'retry');
});

test('backoff : 1 s, doublée, 30 s au plus', () => {
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 20].map(backoff), [1000, 2000, 4000, 8000, 16000, 30000, 30000, 30000]);
});

import { mock } from 'node:test';
import { setFetch, setSessionLostHandler } from './api.ts';
import { sendFrame, startLive } from './live.ts';

class FakeWS {
  static OPEN = 1;
  static all: FakeWS[] = [];
  readyState = 1;
  onmessage: ((e: { data: string }) => void) | null = null;
  onclose: ((e: { code: number }) => void) | null = null;
  onerror: (() => void) | null = null;
  url: string;
  constructor(url: string) {
    this.url = url;
    FakeWS.all.push(this);
  }
  sent: string[] = [];
  send(d: string) {
    this.sent.push(d);
  }
  close() {}
}

let listeners: Record<string, (() => void)[]> = {};

async function withFakes(fn: () => Promise<void>) {
  const g = globalThis as Record<string, unknown>;
  const saved = { WebSocket: g.WebSocket, location: g.location, window: g.window };
  FakeWS.all = [];
  listeners = {};
  g.WebSocket = FakeWS;
  g.location = { protocol: 'http:', host: 'localhost:8080' };
  g.window = {
    addEventListener(t: string, l: () => void) { (listeners[t] ??= []).push(l); },
    removeEventListener(t: string, l: () => void) { listeners[t] = (listeners[t] ?? []).filter((x) => x !== l); },
  };
  mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 1_000_000 });
  try {
    await fn();
  } finally {
    mock.timers.reset();
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete g[k];
      else g[k] = v;
    }
    setSessionLostHandler(() => {});
  }
}

const flush = () => new Promise<void>((r) => setImmediate(r));

test('fermeture 1006 : attente 1 s, me(), nouvelle WebSocket', () =>
  withFakes(async () => {
    const urls: string[] = [];
    setFetch(async (url) => {
      urls.push(String(url));
      return new Response(JSON.stringify({}), { status: 200 });
    });
    const stop = startLive();
    assert.equal(FakeWS.all.length, 1);
    FakeWS.all[0].onclose?.({ code: 1006 });
    mock.timers.tick(999);
    await flush();
    assert.equal(FakeWS.all.length, 1);
    mock.timers.tick(1);
    await flush();
    await flush();
    assert.deepEqual(urls, ['/api/identity/me']);
    assert.equal(FakeWS.all.length, 2);
    stop();
  }));

test('me() refusé en 401 : aucune nouvelle WebSocket', () =>
  withFakes(async () => {
    setSessionLostHandler(() => {});
    setFetch(async () => new Response(JSON.stringify({ code: 'unauthenticated' }), { status: 401 }));
    const stop = startLive();
    FakeWS.all[0].onclose?.({ code: 1006 });
    mock.timers.tick(1000);
    for (let i = 0; i < 5; i++) await flush();
    assert.equal(FakeWS.all.length, 1);
    stop();
  }));

test('sendFrame : écrit sur une socket ouverte, se tait sinon', () =>
  withFakes(async () => {
    sendFrame('typing', { conversation_id: 'x' }); // aucune socket : rien
    const stop = startLive();
    sendFrame('typing', { conversation_id: 'c' });
    assert.deepEqual(FakeWS.all[0].sent, [JSON.stringify({ type: 'typing', data: { conversation_id: 'c' } })]);
    FakeWS.all[0].readyState = 3;
    sendFrame('typing', { conversation_id: 'c' });
    assert.equal(FakeWS.all[0].sent.length, 1);
    stop();
    sendFrame('typing', { conversation_id: 'c' });
  }));

test('pointermove : activity au plus une fois par 60 s', () =>
  withFakes(async () => {
    const stop = startLive();
    const move = () => (listeners.pointermove ?? []).forEach((l) => l());
    const n = () => FakeWS.all[0].sent.filter((x) => x.includes('"activity"')).length;
    move();
    assert.equal(n(), 1);
    mock.timers.tick(30_000);
    move();
    assert.equal(n(), 1);
    mock.timers.tick(30_000);
    move();
    assert.equal(n(), 2);
    stop();
    assert.equal((listeners.pointermove ?? []).length, 0);
  }));

test('pointermove : socket fermée, aucune trame activity', () =>
  withFakes(async () => {
    const stop = startLive();
    FakeWS.all[0].readyState = 3;
    mock.timers.tick(60_000);
    (listeners.pointermove ?? []).forEach((l) => l());
    assert.equal(FakeWS.all[0].sent.length, 0);
    stop();
  }));

test('fermeture 4003 : navigation vers /login?expired=1, aucun nouvel essai', () =>
  withFakes(async () => {
    const g = globalThis as Record<string, unknown>;
    const saved = { history: g.history, dispatchEvent: g.dispatchEvent, PopStateEvent: g.PopStateEvent };
    const pushed: string[] = [];
    g.history = { pushState: (_s: unknown, _t: string, path: string) => pushed.push(path) };
    g.dispatchEvent = () => true;
    g.PopStateEvent = class {};
    try {
      const stop = startLive();
      FakeWS.all[0].onclose?.({ code: 4003 });
      assert.deepEqual(pushed, ['/login?expired=1']);
      mock.timers.tick(30000);
      await flush();
      assert.equal(FakeWS.all.length, 1);
      stop();
    } finally {
      for (const [k, v] of Object.entries(saved)) {
        if (v === undefined) delete g[k];
        else g[k] = v;
      }
    }
  }));
