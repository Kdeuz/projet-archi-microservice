// Test de charge E02 et E03 : latence de livraison des messages directs puis des messages de groupe
// (OKR-1) avec 50 connectés (OKR-2).
// Une seule horloge, celle de k6 (AD-35). Lancé par `load/run.sh`.
import http from 'k6/http';
import exec from 'k6/execution';
import { WebSocket } from 'k6/websockets';
import { Counter, Trend } from 'k6/metrics';
import { sleep, fail } from 'k6';

const BASE_URL = __ENV.BASE_URL || 'http://web';
const ORIGIN = __ENV.ORIGIN || 'http://localhost:8080';
const MAILPIT_URL = __ENV.MAILPIT_URL || 'http://mailpit:8025';
const P95_MAX_MS = Number(__ENV.P95_MAX_MS || 1000);
const WS_URL = BASE_URL.replace(/^http/, 'ws') + '/ws';
const USERS = 50;
const GROUP_SIZE = 5;
const PASSWORD = 'charge-test-12';
const JSON_HEADERS = { 'Content-Type': 'application/json' };

const latence = new Trend('latence_livraison', true);
const livraisons = new Counter('livraisons');
const envoisRefuses = new Counter('envois_refuses');
const latenceGroupes = new Trend('latence_groupes', true);
const livraisonsGroupes = new Counter('livraisons_groupes');
const envoisRefusesGroupes = new Counter('envois_refuses_groupes');

export const options = {
  setupTimeout: '300s',
  scenarios: {
    essai: {
      executor: 'per-vu-iterations',
      vus: 1,
      iterations: 1,
      maxDuration: '20s',
      exec: 'essai',
    },
    charge: {
      executor: 'per-vu-iterations',
      vus: USERS,
      iterations: 1,
      startTime: '20s',
      maxDuration: '2m',
      exec: 'charge',
    },
    groupes: {
      executor: 'per-vu-iterations',
      vus: USERS,
      iterations: 1,
      startTime: '100s',
      maxDuration: '2m',
      exec: 'groupes',
    },
  },
  thresholds: {
    latence_livraison: ['p(95)<' + P95_MAX_MS],
    livraisons: ['count>0'],
    envois_refuses: ['count==0'],
    latence_groupes: ['p(95)<' + P95_MAX_MS],
    livraisons_groupes: ['count>0'],
    envois_refuses_groupes: ['count==0'],
  },
};

function api(method, service, path, body, cookie, extra) {
  const headers = Object.assign({}, JSON_HEADERS, extra || {});
  if (cookie) headers.Cookie = 'access_token=' + cookie;
  return http.request(method, `${BASE_URL}/api/${service}${path}`, body === null ? null : JSON.stringify(body), {
    headers,
    redirects: 0,
  });
}

function expect(res, statuses, step) {
  if (!statuses.includes(res.status)) {
    fail(`${step} : statut ${res.status}, attendu ${statuses.join('/')} : ${String(res.body).slice(0, 200)}`);
  }
}

function verificationToken(email) {
  for (let i = 0; i < 60; i++) {
    const found = http.get(`${MAILPIT_URL}/api/v1/search?query=${encodeURIComponent('to:' + email)}`);
    if (found.status === 200) {
      const messages = found.json('messages') || [];
      if (messages.length > 0) {
        const mail = http.get(`${MAILPIT_URL}/api/v1/message/${messages[0].ID}`);
        const m = /token=([A-Za-z0-9_-]+)/.exec(mail.json('Text') || '');
        if (m) return m[1];
      }
    }
    sleep(0.5);
  }
  return fail(`mail de vérification introuvable pour ${email}`);
}

function requestFriendship(from, username) {
  for (let i = 0; i < 40; i++) {
    const res = api('POST', 'core', '/friend-requests', { username }, from.token);
    if (res.status === 404) {
      sleep(0.5);
      continue;
    }
    expect(res, [200, 201], 'demande d’ami');
    return res.json('friendship_id');
  }
  return fail(`profil ${username} jamais copié dans core`);
}

export function setup() {
  const prefix = Date.now().toString(36);
  const users = [];
  for (let i = 0; i < USERS; i++) {
    const username = `lt${prefix}_${i}`;
    const email = `${username}@charge.test`;
    expect(api('POST', 'identity', '/accounts', { email, username, password: PASSWORD }, null), [202], 'inscription');
    users.push({ username, email });
  }
  for (const u of users) {
    expect(api('POST', 'identity', '/accounts/verify', { token: verificationToken(u.email) }, null), [204], 'vérification');
  }
  for (const u of users) {
    const res = api('POST', 'identity', '/sessions', { identifier: u.username, password: PASSWORD }, null);
    expect(res, [204], 'connexion');
    const cookie = res.cookies.access_token;
    if (!cookie || cookie.length === 0) fail('cookie access_token absent');
    u.token = cookie[0].value;
    const me = api('GET', 'identity', '/me', null, u.token);
    expect(me, [200], 'profil');
    u.user_id = me.json('id');
  }
  for (let k = 0; k < USERS / 2; k++) {
    const a = users[2 * k];
    const b = users[2 * k + 1];
    const friendship = requestFriendship(a, b.username);
    expect(api('POST', 'core', `/friend-requests/${friendship}/accept`, null, b.token), [200], 'acceptation');
    const dm = api('POST', 'core', '/dms', { user_id: b.user_id }, a.token);
    expect(dm, [200, 201], 'ouverture du DM');
    a.conversation_id = b.conversation_id = dm.json('conversation_id');
  }
  // Groupes : 10 groupes de 5, le premier membre crée avec les 4 autres, amis acceptés.
  for (let g = 0; g < USERS / GROUP_SIZE; g++) {
    const first = g * GROUP_SIZE;
    const creator = users[first];
    const members = users.slice(first + 1, first + GROUP_SIZE);
    members.forEach((m, j) => {
      if (Math.floor(first / 2) === Math.floor((first + 1 + j) / 2)) return;
      const friendship = requestFriendship(creator, m.username);
      expect(api('POST', 'core', `/friend-requests/${friendship}/accept`, null, m.token), [200], 'acceptation groupe');
    });
    const res = api('POST', 'core', '/groups', { member_ids: members.map((m) => m.user_id) }, creator.token);
    expect(res, [201], 'création du groupe');
    const gid = res.json('conversation_id');
    for (let i = first; i < first + GROUP_SIZE; i++) users[i].group_conversation_id = gid;
  }
  return users.map((u) => ({
    user_id: u.user_id,
    token: u.token,
    conversation_id: u.conversation_id,
    group_conversation_id: u.group_conversation_id,
  }));
}

const closing = new Set();

// Fermeture voulue : l'erreur de clôture qui suit n'en est pas une.
function stop(ws) {
  closing.add(ws);
  ws.close();
}

function openSocket(user, onFrame, onOpen, onError) {
  let ready = false;
  const ws = new WebSocket(WS_URL, null, {
    headers: { Origin: ORIGIN, Cookie: 'access_token=' + user.token },
  });
  ws.onmessage = (event) => {
    let frame;
    try {
      frame = JSON.parse(event.data);
    } catch (e) {
      return;
    }
    // Le gateway ne livre qu'aux connexions prêtes : `presence.self` est la première trame.
    if (frame.type === 'presence.self' && !ready) {
      ready = true;
      onOpen(ws);
    }
    if (frame.type === 'message.created') onFrame(frame.data.message);
  };
  ws.onerror = (e) => {
    if (closing.has(ws)) return;
    const detail = typeof e.error === 'function' ? e.error() : e.error;
    const text = `WebSocket : ${detail || 'erreur'}`;
    if (onError) onError(text);
    else fail(text);
  };
  return ws;
}

function uuid4() {
  return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, (c) => {
    const r = Math.floor(Math.random() * 16);
    return (c === 'x' ? r : (r & 3) | 8).toString(16);
  });
}

function send(user, content) {
  return http.asyncRequest(
    'POST',
    `${BASE_URL}/api/core/conversations/${user.conversation_id}/messages`,
    JSON.stringify({ content }),
    {
      headers: Object.assign({}, JSON_HEADERS, {
        Cookie: 'access_token=' + user.token,
        'Idempotency-Key': uuid4(),
      }),
    },
  );
}

// Essai : un message, deux sockets. Sans trame en 10 s, le test s'arrête.
export function essai(users) {
  const [a, b] = users;
  let done = false;
  const guard = setTimeout(() => {
    if (!done) exec.test.abort('essai : aucune trame message.created en 10 s');
  }, 10000);
  let wsA;
  let wsB;
  let opened = 0;
  const ready = () => {
    if (++opened === 2) {
      send(a, 'essai').then((res) => {
        if (res.status !== 201) exec.test.abort(`essai : envoi en statut ${res.status}`);
      });
    }
  };
  wsA = openSocket(a, () => {}, ready, (text) => exec.test.abort('essai : ' + text));
  wsB = openSocket(
    b,
    (message) => {
      if (message.author_id === b.user_id || done) return;
      done = true;
      clearTimeout(guard);
      stop(wsA);
      stop(wsB);
    },
    ready,
    (text) => exec.test.abort('essai : ' + text),
  );
}

// Charge : l'utilisateur n est le VU n. Un message toutes les 2 s pendant 60 s.
export function charge(users) {
  const me = users[exec.scenario.iterationInTest];
  let timer;
  const ws = openSocket(
    me,
    (message) => {
      if (message.author_id === me.user_id) return;
      const m = /^t=(\d+)$/.exec(message.content || '');
      if (m) {
        latence.add(Date.now() - Number(m[1]));
        livraisons.add(1);
      }
    },
    (socket) => {
      setTimeout(() => {
        timer = setInterval(() => {
          send(me, 't=' + Date.now()).then((res) => {
            if (res.status !== 201) envoisRefuses.add(1);
          });
        }, 2000);
        setTimeout(() => {
          clearInterval(timer);
          setTimeout(() => stop(socket), 2000);
        }, 60000);
      }, 5000);
    },
  );
  return ws;
}

// Groupes : l'utilisateur n est le VU n. Même rythme que `charge`, dans le groupe de l'utilisateur.
export function groupes(users) {
  const me = users[exec.scenario.iterationInTest];
  let timer;
  return openSocket(
    me,
    (message) => {
      if (message.conversation_id !== me.group_conversation_id || message.author_id === me.user_id) return;
      const m = /^t=(\d+)$/.exec(message.content || '');
      if (m) {
        latenceGroupes.add(Date.now() - Number(m[1]));
        livraisonsGroupes.add(1);
      }
    },
    (socket) => {
      setTimeout(() => {
        timer = setInterval(() => {
          send({ token: me.token, conversation_id: me.group_conversation_id }, 't=' + Date.now()).then((res) => {
            if (res.status !== 201) envoisRefusesGroupes.add(1);
          });
        }, 2000);
        setTimeout(() => {
          clearInterval(timer);
          setTimeout(() => stop(socket), 2000);
        }, 60000);
      }, 5000);
    },
  );
}

export function handleSummary(data) {
  const m = data.metrics.latence_livraison;
  const p95 = m && m.values ? m.values['p(95)'] : null;
  const c = data.metrics.livraisons;
  const count = c && c.values ? c.values.count : 0;
  const r = data.metrics.envois_refuses;
  const refused = r && r.values ? r.values.count : 0;
  const gm = data.metrics.latence_groupes;
  const gp95 = gm && gm.values ? gm.values['p(95)'] : null;
  const gc = data.metrics.livraisons_groupes;
  const gcount = gc && gc.values ? gc.values.count : 0;
  const gr = data.metrics.envois_refuses_groupes;
  const grefused = gr && gr.values ? gr.values.count : 0;
  const summary = {
    refused_sends: refused,
    p95_ms: p95,
    count,
    threshold: 'p(95)<' + P95_MAX_MS,
    threshold_ok: p95 !== null && count > 0 && refused === 0 && p95 < P95_MAX_MS,
    groups_p95_ms: gp95,
    groups_count: gcount,
    groups_refused_sends: grefused,
    groups_threshold_ok: gp95 !== null && gcount > 0 && grefused === 0 && gp95 < P95_MAX_MS,
  };
  return {
    '/out/summary.json': JSON.stringify(summary, null, 2),
    stdout: `\nlatence_livraison : p95=${p95} ms, ${count} mesures, seuil ${summary.threshold} : ${summary.threshold_ok ? 'ok' : 'dépassé'}\n` +
      `latence_groupes : p95=${gp95} ms, ${gcount} mesures, seuil ${summary.threshold} : ${summary.groups_threshold_ok ? 'ok' : 'dépassé'}\n`,
  };
}
