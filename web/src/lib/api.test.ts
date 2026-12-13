import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError, login, me, setFetch, setSessionLostHandler } from './api.ts';

const problem = (status: number, code: string, headers: Record<string, string> = {}, extra = {}) =>
  new Response(JSON.stringify({ code, ...extra }), {
    status,
    headers: { 'Content-Type': 'application/problem+json', ...headers },
  });
const json = (v: unknown) => new Response(JSON.stringify(v), { status: 200 });
const user = { id: '1', email: 'a@b.c', username: 'lea.k', avatar_file_id: null, chosen_presence: 'online' };

test('problem+json et Retry-After lus', async () => {
  setFetch(async () => problem(429, 'rate_limited', { 'Retry-After': '45' }));
  await assert.rejects(login('x', 'y'), (e: ApiError) => e.code === 'rate_limited' && e.retryAfter === 45);
});

test('account_unverified porte can_resend', async () => {
  setFetch(async () => problem(403, 'account_unverified', {}, { can_resend: true }));
  await assert.rejects(login('x', 'y'), (e: ApiError) => e.canResend && e.status === 403);
});

test('401 : un renouvellement, appel rejoué', async () => {
  const calls: string[] = [];
  let first = true;
  setFetch(async (url) => {
    calls.push(String(url));
    if (String(url).endsWith('/me')) {
      if (first) {
        first = false;
        return problem(401, 'unauthenticated');
      }
      return json(user);
    }
    return new Response(null, { status: 204 });
  });
  assert.deepEqual(await me(), user);
  assert.deepEqual(calls, ['/api/identity/me', '/api/identity/sessions/refresh', '/api/identity/me']);
});

test('appels concurrents : un seul renouvellement', async () => {
  let refreshes = 0;
  let expired = true;
  setFetch(async (url) => {
    if (String(url).endsWith('/sessions/refresh')) {
      refreshes++;
      await new Promise((r) => setTimeout(r, 10));
      expired = false;
      return new Response(null, { status: 204 });
    }
    return expired ? problem(401, 'unauthenticated') : json(user);
  });
  await Promise.all([me(), me(), me()]);
  assert.equal(refreshes, 1);
});

test('renouvellement refusé : session perdue signalée', async () => {
  let lost = 0;
  setSessionLostHandler(() => lost++);
  setFetch(async (url) =>
    String(url).endsWith('/sessions/refresh') ? problem(401, 'unauthenticated') : problem(401, 'unauthenticated'),
  );
  await assert.rejects(me(), (e: ApiError) => e.code === 'unauthenticated');
  assert.equal(lost, 1);
  setSessionLostHandler(() => {});
});

test('invalid_credentials ne déclenche aucun renouvellement', async () => {
  const calls: string[] = [];
  setFetch(async (url) => {
    calls.push(String(url));
    return problem(401, 'invalid_credentials');
  });
  await assert.rejects(login('x', 'y'), (e: ApiError) => e.code === 'invalid_credentials');
  assert.equal(calls.length, 1);
});

test('réseau coupé', async () => {
  setFetch(async () => {
    throw new TypeError('fail');
  });
  await assert.rejects(login('x', 'y'), NetworkError);
});
