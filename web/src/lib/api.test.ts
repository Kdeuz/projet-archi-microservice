import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  ApiError,
  NetworkError,
  avatarTicket,
  avatarUrl,
  changeUsername,
  uploadFile,
  addMember, excludeMember, imageTicket, leaveSpace, setAddPolicy, setNickname, spaceImageUrl, transferAdmin, updateSpace, uploadImage,
  confirmEmailChange,
  login,
  me,
  requestEmailChange,
  requestPasswordChange,
  requestPasswordReset,
  setFetch,
  setPassword,
  setPresence,
  setSessionLostHandler,
  requestExport, listExports, downloadExport, deleteAccount,
} from './api.ts';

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

import * as core from './api.ts';

function record(res: () => Response) {
  const calls: { url: string; method: string; body?: string }[] = [];
  setFetch(async (url, init) => {
    calls.push({ url: String(url), method: String(init?.method), body: init?.body as string | undefined });
    return res();
  });
  return calls;
}

test('core : URL, méthode et corps de chaque appel', async () => {
  const calls = record(() => new Response(null, { status: 204 }));
  await core.removeFriend('u1');
  await core.refuseRequest('f1');
  await core.cancelRequest('f1');
  await core.block('u1');
  await core.unblock('u1');
  assert.deepEqual(
    calls.map((c) => `${c.method} ${c.url}`),
    [
      'DELETE /api/core/friends/u1',
      'POST /api/core/friend-requests/f1/refuse',
      'DELETE /api/core/friend-requests/f1',
      'PUT /api/core/blocks/u1',
      'DELETE /api/core/blocks/u1',
    ],
  );
});

test('core : lectures, demande et acceptation', async () => {
  const calls = record(() => json({ friends: [], incoming: [], outgoing: [], blocks: [], status: 'requested' }));
  await core.friends();
  await core.friendRequests();
  await core.blocks();
  await core.sendFriendRequest('lea.k');
  await core.acceptRequest('f1');
  assert.deepEqual(
    calls.map((c) => `${c.method} ${c.url}`),
    [
      'GET /api/core/friends',
      'GET /api/core/friend-requests',
      'GET /api/core/blocks',
      'POST /api/core/friend-requests',
      'POST /api/core/friend-requests/f1/accept',
    ],
  );
  assert.equal(calls[3].body, JSON.stringify({ username: 'lea.k' }));
});

test('core : 401 renouvelle via identity puis rejoue', async () => {
  const calls: string[] = [];
  let first = true;
  setFetch(async (url) => {
    calls.push(String(url));
    if (String(url) === '/api/core/friends' && first) {
      first = false;
      return problem(401, 'unauthenticated');
    }
    if (String(url).endsWith('/sessions/refresh')) return new Response(null, { status: 204 });
    return json({ friends: [] });
  });
  assert.deepEqual(await core.friends(), { friends: [] });
  assert.deepEqual(calls, ['/api/core/friends', '/api/identity/sessions/refresh', '/api/core/friends']);
});

test('client MP : URL, méthode, corps et en-tête', async () => {
  const seen: { url: string; init: RequestInit }[] = [];
  setFetch(async (url, init) => {
    seen.push({ url: String(url), init: init as RequestInit });
    return json({});
  });
  const api = await import('./api.ts');
  await api.openDm('u1');
  await api.conversations();
  await api.messagesPage('c1');
  await api.messagesPage('c1', 7);
  await api.changes('c1', 3);
  await api.sendMessage('c1', 'salut', 'k1');
  await api.editMessage('c1', 'm1', 'x');
  await api.deleteMessage('c1', 'm1');
  await api.serverClock();
  await api.sendLatencySamples([{ message_id: 'm', latency_ms: 5 }]);
  const row = (i: number) => [seen[i].init.method, seen[i].url, seen[i].init.body];
  assert.deepEqual(row(0), ['POST', '/api/core/dms', '{"user_id":"u1"}']);
  assert.deepEqual(row(1), ['GET', '/api/core/conversations', undefined]);
  assert.equal(seen[2].url, '/api/core/conversations/c1/messages');
  assert.equal(seen[3].url, '/api/core/conversations/c1/messages?before_seq=7');
  assert.equal(seen[4].url, '/api/core/conversations/c1/changes?after_seq=3');
  assert.deepEqual(row(5), ['POST', '/api/core/conversations/c1/messages', '{"content":"salut"}']);
  assert.equal((seen[5].init.headers as Record<string, string>)['Idempotency-Key'], 'k1');
  assert.deepEqual(row(6), ['PATCH', '/api/core/conversations/c1/messages/m1', '{"content":"x"}']);
  assert.deepEqual(row(7), ['DELETE', '/api/core/conversations/c1/messages/m1', undefined]);
  assert.equal(seen[8].url, '/api/core/clock');
  assert.deepEqual(row(9), ['POST', '/api/core/latency-samples', '{"samples":[{"message_id":"m","latency_ms":5}]}']);
});

import { createGroup, markRead, removeMessage, spaceMembers, spaces } from './api.ts';

test('appels des groupes : URL, méthode, corps', async () => {
  const seen: { url: string; method?: string; body?: unknown }[] = [];
  setFetch(async (url, init) => {
    seen.push({ url: String(url), method: init?.method, body: init?.body });
    return new Response(null, { status: 204 });
  });
  await createGroup(['u1', 'u2'], null);
  await spaces();
  await spaceMembers('s/1');
  await markRead('c1', 7);
  await removeMessage('c1', 'm1');
  assert.deepEqual(seen, [
    { url: '/api/core/groups', method: 'POST', body: JSON.stringify({ member_ids: ['u1', 'u2'], name: null }) },
    { url: '/api/core/spaces', method: 'GET', body: undefined },
    { url: '/api/core/spaces/s%2F1/members', method: 'GET', body: undefined },
    { url: '/api/core/conversations/c1/read-marker', method: 'PUT', body: JSON.stringify({ seq: 7 }) },
    { url: '/api/core/conversations/c1/messages/m1/removal', method: 'POST', body: undefined },
  ]);
});

test('appels sans session : chemin, corps, aucun renouvellement sur 401', async () => {
  const calls: { url: string; method?: string; body?: string }[] = [];
  setFetch(async (url, init) => {
    calls.push({ url: String(url), method: init?.method, body: init?.body as string });
    return problem(401, 'unauthenticated');
  });
  await assert.rejects(requestPasswordReset('a@b.c'));
  await assert.rejects(setPassword('tok', 'abcd'));
  await assert.rejects(confirmEmailChange('tok'));
  assert.deepEqual(
    calls.map((c) => [c.url, c.method, c.body]),
    [
      ['/api/identity/password-resets', 'POST', '{"email":"a@b.c"}'],
      ['/api/identity/passwords', 'POST', '{"token":"tok","new_password":"abcd"}'],
      ['/api/identity/email-changes/confirm', 'POST', '{"token":"tok"}'],
    ],
  );
});

test('/me/* : renouvellement puis appel rejoué', async () => {
  const calls: string[] = [];
  let first = true;
  setFetch(async (url, init) => {
    calls.push(String(url));
    if (String(url).includes('/me/') && first) {
      first = false;
      return problem(401, 'unauthenticated');
    }
    if (String(url).endsWith('/email-changes')) assert.equal(init?.body, '{"new_email":"n@b.c"}');
    return new Response(null, { status: 202 });
  });
  await requestEmailChange('n@b.c');
  await requestPasswordChange();
  assert.deepEqual(calls, [
    '/api/identity/me/email-changes',
    '/api/identity/sessions/refresh',
    '/api/identity/me/email-changes',
    '/api/identity/me/password-changes',
  ]);
});

test('410 lu comme link_invalid', async () => {
  setFetch(async () => problem(410, 'link_invalid'));
  await assert.rejects(confirmEmailChange('t'), (e: ApiError) => e.status === 410 && e.code === 'link_invalid');
});

test('changeUsername : PATCH /me avec le pseudo', async () => {
  let seen: { url: string; init?: RequestInit } | null = null;
  setFetch(async (url, init) => {
    seen = { url: String(url), init };
    return json({ ...user, username: 'neo' });
  });
  assert.equal((await changeUsername('neo')).username, 'neo');
  assert.equal(seen!.url, '/api/identity/me');
  assert.equal(seen!.init!.method, 'PATCH');
  assert.equal(seen!.init!.body, JSON.stringify({ username: 'neo' }));
});

test('changeUsername et avatarTicket : renouvellement sur 401', async () => {
  for (const run of [() => changeUsername('neo'), () => avatarTicket()]) {
    const calls: string[] = [];
    let first = true;
    setFetch(async (url) => {
      calls.push(String(url));
      if (String(url).endsWith('/sessions/refresh')) return new Response(null, { status: 204 });
      if (first) {
        first = false;
        return problem(401, 'unauthenticated');
      }
      return json({ ...user, ticket: 't', upload_url: '/api/media/files?ticket=t', expires_at: 'x' });
    });
    await run();
    assert.equal(calls.length, 3);
    assert.equal(calls[1], '/api/identity/sessions/refresh');
  }
});

test('avatarTicket : POST sans corps', async () => {
  let seen: RequestInit | undefined;
  setFetch(async (_url, init) => {
    seen = init;
    return json({ ticket: 't', upload_url: '/api/media/files?ticket=t', expires_at: 'x' });
  });
  assert.equal((await avatarTicket()).upload_url, '/api/media/files?ticket=t');
  assert.equal(seen!.method, 'POST');
  assert.equal(seen!.body, undefined);
});

test('uploadFile : Blob brut, sans Content-Type JSON', async () => {
  let seen: { url: string; init?: RequestInit } | null = null;
  setFetch(async (url, init) => {
    seen = { url: String(url), init };
    return json({ file_id: 'f1' });
  });
  const blob = new Blob(['abc'], { type: 'image/png' });
  assert.deepEqual(await uploadFile('/api/media/files?ticket=t', blob), { file_id: 'f1' });
  assert.equal(seen!.url, '/api/media/files?ticket=t');
  assert.equal(seen!.init!.method, 'POST');
  assert.equal(seen!.init!.body, blob);
  assert.equal(seen!.init!.credentials, 'same-origin');
  assert.equal(new Headers(seen!.init!.headers).has('Content-Type'), false);
});

test('uploadFile : pas de renouvellement sur 401, 413 et 415 lus', async () => {
  const calls: string[] = [];
  setFetch(async (url) => {
    calls.push(String(url));
    return problem(401, 'unauthenticated');
  });
  await assert.rejects(uploadFile('/u', new Blob(['x'])), (e: ApiError) => e.status === 401);
  assert.equal(calls.length, 1);
  setFetch(async () => problem(413, 'file_too_large'));
  await assert.rejects(uploadFile('/u', new Blob(['x'])), (e: ApiError) => e.code === 'file_too_large');
  setFetch(async () => problem(415, 'unsupported_type'));
  await assert.rejects(uploadFile('/u', new Blob(['x'])), (e: ApiError) => e.code === 'unsupported_type');
  setFetch(async () => {
    throw new Error('x');
  });
  await assert.rejects(uploadFile('/u', new Blob(['x'])), NetworkError);
});

test('avatarUrl : identifiant encodé ou avatar par défaut', () => {
  assert.equal(avatarUrl('a b'), '/api/media/avatars/a%20b');
  assert.equal(avatarUrl(null), '/avatar-defaut.svg');
});

test('changeUsername : 409 username_taken et 422 invalid_username', async () => {
  setFetch(async () => problem(409, 'username_taken'));
  await assert.rejects(changeUsername('neo'), (e: ApiError) => e instanceof ApiError && e.code === 'username_taken');
  setFetch(async () => problem(422, 'invalid_username'));
  await assert.rejects(changeUsername('N'), (e: ApiError) => e instanceof ApiError && e.code === 'invalid_username');
});

test('uploadFile : 403 ticket_invalid', async () => {
  setFetch(async () => problem(403, 'ticket_invalid'));
  await assert.rejects(uploadFile('/u', new Blob(['x'])), (e: ApiError) => e instanceof ApiError && e.code === 'ticket_invalid');
});

test('changeUsername et avatarTicket : renouvellement refusé, session perdue', async () => {
  for (const run of [() => changeUsername('neo'), () => avatarTicket()]) {
    let lost = 0;
    setSessionLostHandler(() => lost++);
    setFetch(async () => problem(401, 'unauthenticated'));
    await assert.rejects(run(), (e: ApiError) => e.code === 'unauthenticated');
    assert.equal(lost, 1);
    setSessionLostHandler(() => {});
  }
});

test('appels de membres et de personnalisation : URL, méthode, corps', async () => {
  const seen: { url: string; init: RequestInit }[] = [];
  setFetch(async (url, init) => {
    seen.push({ url: String(url), init: init as RequestInit });
    return new Response(null, { status: 204 });
  });
  await setAddPolicy('s', 'all_members');
  await transferAdmin('s', 'u');
  await updateSpace('s', { name: null });
  await imageTicket('s', 'icon');
  await addMember('s', 'u');
  await excludeMember('s', 'u');
  await leaveSpace('s');
  await leaveSpace('s', 'n');
  await setNickname('s', 'u', null);
  const got = seen.map((r) => [r.init.method, r.url, r.init.body]);
  assert.deepEqual(got, [
    ['PATCH', '/api/core/groups/s', '{"add_policy":"all_members"}'],
    ['PUT', '/api/core/groups/s/admin', '{"user_id":"u"}'],
    ['PATCH', '/api/core/spaces/s', '{"name":null}'],
    ['POST', '/api/core/spaces/s/image-upload-tickets', '{"slot":"icon"}'],
    ['POST', '/api/core/spaces/s/members', '{"user_id":"u"}'],
    ['DELETE', '/api/core/spaces/s/members/u', undefined],
    ['DELETE', '/api/core/spaces/s/members/me', undefined],
    ['DELETE', '/api/core/spaces/s/members/me?successor_id=n', undefined],
    ['PUT', '/api/core/spaces/s/members/u/nickname', '{"nickname":null}'],
  ]);
  assert.equal(spaceImageUrl('f'), '/api/media/space-images/f');
});

test('uploadImage : Blob intact, sans type JSON, sans renouvellement', async () => {
  const calls: { url: string; init: RequestInit }[] = [];
  setFetch(async (url, init) => {
    calls.push({ url: String(url), init: init as RequestInit });
    return problem(401, 'unauthenticated');
  });
  const blob = new Blob(['abc'], { type: 'image/png' });
  await assert.rejects(uploadImage('/api/media/files?ticket=t', blob), (e: ApiError) => e.status === 401);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].init.body, blob);
  assert.equal((calls[0].init.headers as Record<string, string>)['Content-Type'], undefined);
});

test('setPresence : PUT /api/identity/me/presence {status}', async () => {
  let got: { url: string; method?: string; body?: unknown } | null = null;
  setFetch(async (url, init) => {
    got = { url: String(url), method: init?.method, body: init?.body };
    return new Response(null, { status: 204 });
  });
  await setPresence('dnd');
  assert.deepEqual(got, { url: '/api/identity/me/presence', method: 'PUT', body: '{"status":"dnd"}' });
});

test('POST /me/exports : corps du 202 lu', async () => {
  setFetch(async (url, init) => {
    assert.equal(String(url), '/api/identity/me/exports');
    assert.equal(init?.method, 'POST');
    return new Response(JSON.stringify({ export_id: 'e1', deadline_at: '2026-12-17T17:05:00Z' }), { status: 202 });
  });
  assert.deepEqual(await requestExport(), { export_id: 'e1', deadline_at: '2026-12-17T17:05:00Z' });
});

test('GET /me/exports', async () => {
  setFetch(async () => json({ exports: [{ export_id: 'e1', status: 'ready', requested_at: 'a', deadline_at: 'b' }] }));
  assert.equal((await listExports()).exports[0].status, 'ready');
});

test('downloadExport rend le Blob, lève sur 410 et 409', async () => {
  setFetch(async (url) => {
    assert.equal(String(url), '/api/identity/me/exports/e1/download');
    return new Response('zip', { status: 200 });
  });
  assert.equal(await (await downloadExport('e1')).text(), 'zip');
  setFetch(async () => problem(410, 'export_unavailable'));
  await assert.rejects(downloadExport('e1'), (e: ApiError) => e.status === 410 && e.code === 'export_unavailable');
  setFetch(async () => problem(409, 'export_not_ready'));
  await assert.rejects(downloadExport('e1'), (e: ApiError) => e.code === 'export_not_ready');
});

test('deleteAccount : méthode, corps, 403 sans renouvellement', async () => {
  const calls: string[] = [];
  setFetch(async (url, init) => {
    calls.push(String(url));
    assert.equal(init?.method, 'DELETE');
    assert.equal(init?.body, '{"password":"pw"}');
    return new Response(null, { status: 204 });
  });
  await deleteAccount('pw');
  setFetch(async (url) => {
    calls.push(String(url));
    return problem(403, 'password_incorrect');
  });
  await assert.rejects(deleteAccount('pw'), (e: ApiError) => e.code === 'password_incorrect');
  assert.ok(calls.every((c) => c === '/api/identity/me'));
});
