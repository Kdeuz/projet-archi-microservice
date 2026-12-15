// Test de charge E02, E03 et E04 : latence de livraison des messages directs, des messages de groupe
// puis des messages de salon (OKR-1), avec 50 puis 500 connectés (OKR-2).
// Palier 50 : 50 utilisateurs, 1 serveur de 50 (seuillé). Palier 500 : 500 utilisateurs, 10 serveurs
// de 50, 5 salons chacun (sans seuil de latence). E04-REQ-62, E04-REQ-63.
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
const TOTAL_USERS = 500;
const SERVER_SIZE = 50;
const SERVERS = TOTAL_USERS / SERVER_SIZE;
const CHANNELS = 5;
// Salons privés par serveur (E05-REQ-33) : réservés au rôle « charge », porté par la moitié paire des membres.
const PRIVATE_CHANNELS = Number(__ENV.PRIVATE_CHANNELS || 1);
const PASSWORD = 'charge-test-12';
const JSON_HEADERS = { 'Content-Type': 'application/json' };

const latence = new Trend('latence_livraison', true);
const livraisons = new Counter('livraisons');
const envoisRefuses = new Counter('envois_refuses');
const latenceGroupes = new Trend('latence_groupes', true);
const livraisonsGroupes = new Counter('livraisons_groupes');
const envoisRefusesGroupes = new Counter('envois_refuses_groupes');
const latenceServeurs50 = new Trend('latence_serveurs50', true);
const livraisonsServeurs50 = new Counter('livraisons_serveurs50');
const envoisServeurs50 = new Counter('envois_serveurs50');
const envoisRefusesServeurs50 = new Counter('envois_refuses_serveurs50');
const fenetreServeurs50 = new Trend('fenetre_serveurs50');
const latenceServeurs500 = new Trend('latence_serveurs500', true);
const livraisonsServeurs500 = new Counter('livraisons_serveurs500');
const envoisServeurs500 = new Counter('envois_serveurs500');
const envoisRefusesServeurs500 = new Counter('envois_refuses_serveurs500');
const fenetreServeurs500 = new Trend('fenetre_serveurs500');
const fuitesSalonsPrives = new Counter('fuites_salons_prives');

export const options = {
  setupTimeout: '900s',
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
    serveurs50: {
      executor: 'per-vu-iterations',
      vus: SERVER_SIZE,
      iterations: 1,
      startTime: '180s',
      maxDuration: '2m',
      exec: 'serveurs50',
    },
    serveurs500: {
      executor: 'per-vu-iterations',
      vus: TOTAL_USERS,
      iterations: 1,
      startTime: '270s',
      maxDuration: '3m',
      exec: 'serveurs500',
    },
  },
  thresholds: {
    latence_livraison: ['p(95)<' + P95_MAX_MS],
    livraisons: ['count>0'],
    envois_refuses: ['count==0'],
    latence_groupes: ['p(95)<' + P95_MAX_MS],
    livraisons_groupes: ['count>0'],
    envois_refuses_groupes: ['count==0'],
    latence_serveurs50: ['p(95)<' + P95_MAX_MS],
    livraisons_serveurs50: ['count>0'],
    envois_refuses_serveurs50: ['count==0'],
    fuites_salons_prives: ['count==0'],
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
  if (!Number.isInteger(PRIVATE_CHANNELS) || PRIVATE_CHANNELS < 0 || PRIVATE_CHANNELS > CHANNELS - 1) {
    fail(`PRIVATE_CHANNELS = ${PRIVATE_CHANNELS} : entier de 0 à ${CHANNELS - 1} attendu`);
  }
  const prefix = Date.now().toString(36);
  const users = [];
  for (let i = 0; i < TOTAL_USERS; i++) {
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
  // Serveurs : 10 serveurs de 50 (utilisateurs 50s..50s+49), 5 salons, les membres rejoignent par invitation.
  for (let s = 0; s < SERVERS; s++) {
    const first = s * SERVER_SIZE;
    const creator = users[first];
    const created = api('POST', 'core', '/servers', { name: 'charge-' + s }, creator.token);
    expect(created, [201], 'création du serveur');
    const sid = created.json('space_id');
    for (let c = 1; c < CHANNELS; c++) {
      expect(api('POST', 'core', `/servers/${sid}/channels`, { name: 'salon-' + c }, creator.token), [201], 'création du salon');
    }
    const listed = api('GET', 'core', `/servers/${sid}/channels`, null, creator.token);
    expect(listed, [200], 'liste des salons');
    const channels = listed.json('channels').map((ch) => ch.conversation_id);
    if (channels.length !== CHANNELS) fail(`serveur ${s} : ${channels.length} salons, attendu ${CHANNELS}`);
    const invite = api('POST', 'core', `/servers/${sid}/invites`, { max_uses: SERVER_SIZE, max_age_seconds: 3600 }, creator.token);
    expect(invite, [201], 'création de l’invitation');
    const code = invite.json('code');
    for (let i = first + 1; i < first + SERVER_SIZE; i++) {
      let joined = false;
      for (let t = 0; t < 40 && !joined; t++) {
        const res = api('POST', 'core', `/invites/${code}/accept`, null, users[i].token);
        if (res.status === 404) {
          sleep(0.5);
          continue;
        }
        expect(res, [200, 201], 'acceptation de l’invitation');
        joined = true;
      }
      if (!joined) fail(`profil ${users[i].username} jamais copié dans core`);
    }
    // Salons privés : les PRIVATE_CHANNELS premiers, réservés au rôle « charge » (AD-60), donné à la
    // moitié paire des membres. Le propriétaire (rang 0) lit tout.
    const hidden = channels.slice(0, PRIVATE_CHANNELS);
    if (hidden.length > 0) {
      const role = api('POST', 'core', `/servers/${sid}/roles`, { name: 'charge', permissions: [] }, creator.token);
      expect(role, [201], 'création du rôle');
      const roleId = role.json('role_id');
      for (const ch of hidden) {
        expect(
          api('PUT', 'core', `/servers/${sid}/channels/${ch}/access`, { private: true, role_ids: [roleId] }, creator.token),
          [200],
          'salon privé',
        );
      }
      for (let i = first + 2; i < first + SERVER_SIZE; i += 2) {
        expect(
          api('PUT', 'core', `/spaces/${sid}/members/${users[i].user_id}/roles`, { role_ids: [roleId] }, creator.token),
          [200],
          'attribution du rôle',
        );
      }
    }
    for (let i = first; i < first + SERVER_SIZE; i++) {
      const reads = (i - first) % 2 === 0;
      users[i].server_channels = reads ? channels : channels.filter((ch) => !hidden.includes(ch));
      users[i].hidden_channels = reads ? [] : hidden;
    }
  }
  return users.map((u) => ({
    user_id: u.user_id,
    token: u.token,
    conversation_id: u.conversation_id,
    group_conversation_id: u.group_conversation_id,
    server_channels: u.server_channels,
    hidden_channels: u.hidden_channels || [],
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

// Serveurs : l'utilisateur n est le VU n. Même rythme que `groupes`, dans les salons de son serveur.
function serverPhase(me, metrics) {
  let timer;
  let k = 0;
  const index = exec.scenario.iterationInTest;
  return openSocket(
    me,
    (message) => {
      // INV-2 : aucune trame d'un salon que ce membre ne lit pas.
      if (me.hidden_channels.includes(message.conversation_id)) fuitesSalonsPrives.add(1);
      if (!me.server_channels.includes(message.conversation_id) || message.author_id === me.user_id) return;
      const m = /^t=(\d+)$/.exec(message.content || '');
      if (m) {
        metrics.latence.add(Date.now() - Number(m[1]));
        metrics.livraisons.add(1);
      }
    },
    (socket) => {
      metrics.fenetre.add(Date.now());
      setTimeout(() => {
        timer = setInterval(() => {
          const channel = me.server_channels[(index + k++) % me.server_channels.length];
          metrics.envois.add(1);
          send({ token: me.token, conversation_id: channel }, 't=' + Date.now()).then((res) => {
            if (res.status !== 201) metrics.refuses.add(1);
          });
        }, 2000);
        setTimeout(() => {
          clearInterval(timer);
          setTimeout(() => {
            metrics.fenetre.add(Date.now());
            stop(socket);
          }, 2000);
        }, 60000);
      }, 5000);
    },
  );
}

const metrics50 = {
  latence: latenceServeurs50,
  livraisons: livraisonsServeurs50,
  envois: envoisServeurs50,
  refuses: envoisRefusesServeurs50,
  fenetre: fenetreServeurs50,
};
const metrics500 = {
  latence: latenceServeurs500,
  livraisons: livraisonsServeurs500,
  envois: envoisServeurs500,
  refuses: envoisRefusesServeurs500,
  fenetre: fenetreServeurs500,
};

export function serveurs50(users) {
  return serverPhase(users[exec.scenario.iterationInTest], metrics50);
}

export function serveurs500(users) {
  return serverPhase(users[exec.scenario.iterationInTest], metrics500);
}

function tierSummary(data, n) {
  const val = (name, key) => {
    const x = data.metrics[name];
    return x && x.values && x.values[key] !== undefined ? x.values[key] : null;
  };
  return {
    p95_ms: val('latence_serveurs' + n, 'p(95)'),
    count: val('livraisons_serveurs' + n, 'count') || 0,
    sends: val('envois_serveurs' + n, 'count') || 0,
    refused_sends: val('envois_refuses_serveurs' + n, 'count') || 0,
    window_start_ms: val('fenetre_serveurs' + n, 'min'),
    window_end_ms: val('fenetre_serveurs' + n, 'max'),
  };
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
  const t50 = tierSummary(data, 50);
  const t500 = tierSummary(data, 500);
  for (const [k, v] of Object.entries(t50)) summary['servers50_' + k] = v;
  for (const [k, v] of Object.entries(t500)) summary['servers500_' + k] = v;
  summary.private_channels_per_server = PRIVATE_CHANNELS;
  const leaks = data.metrics.fuites_salons_prives;
  summary.private_channel_leaks = leaks && leaks.values ? leaks.values.count : 0;
  summary.servers50_threshold_ok =
    t50.p95_ms !== null && t50.count > 0 && t50.refused_sends === 0 && t50.p95_ms < P95_MAX_MS &&
    summary.private_channel_leaks === 0;
  return {
    '/out/summary.json': JSON.stringify(summary, null, 2),
    stdout: `\nlatence_livraison : p95=${p95} ms, ${count} mesures, seuil ${summary.threshold} : ${summary.threshold_ok ? 'ok' : 'dépassé'}\n` +
      `latence_groupes : p95=${gp95} ms, ${gcount} mesures, seuil ${summary.threshold} : ${summary.groups_threshold_ok ? 'ok' : 'dépassé'}\n` +
      `latence_serveurs50 : p95=${t50.p95_ms} ms, ${t50.count} mesures, ${t50.sends} envois, seuil ${summary.threshold} : ${summary.servers50_threshold_ok ? 'ok' : 'dépassé'}\n` +
      `latence_serveurs500 : p95=${t500.p95_ms} ms, ${t500.count} mesures, ${t500.sends} envois, sans seuil\n` +
      `fuites_salons_prives : ${summary.private_channel_leaks} (${PRIVATE_CHANNELS} salon privé par serveur)\n`,
  };
}
