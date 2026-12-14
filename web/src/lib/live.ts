import { ApiError, me } from './api.ts';
import { navigate } from './router.ts';

export interface Frame {
  type: string;
  data: Record<string, unknown>;
}

type Listener = (f: Frame) => void;
const listeners = new Set<Listener>();

/** Abonnement aux trames serveur ; renvoie le désabonnement. */
export function onFrame(l: Listener): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

let send: (type: string, data: Record<string, unknown>) => void = () => {};

/** Écrit une trame client sur la socket courante si elle est ouverte, sinon rien. */
export function sendFrame(type: string, data: Record<string, unknown>): void {
  send(type, data);
}

/** `4003` : session révoquée, retour à `/login` ; sinon nouvel essai. */
export function closeAction(code: number): 'login' | 'retry' {
  return code === 4003 ? 'login' : 'retry';
}

/** Attente avant l'essai `attempt` (0 = premier) : 1 s, doublée, 30 s au plus. */
export function backoff(attempt: number): number {
  return Math.min(1000 * 2 ** Math.max(0, attempt), 30000);
}

const ACTIVITY_MIN_MS = 60_000;

/** Ouvre la WebSocket unique de l'onglet. Renvoie la fonction d'arrêt. */
export function startLive(): () => void {
  let stopped = false;
  let ws: WebSocket | null = null;
  let attempt = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastActivity = 0;

  const connect = () => {
    if (stopped) return;
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const sock = new WebSocket(`${proto}//${location.host}/ws`);
    ws = sock;
    sock.onmessage = (ev) => {
      let f: Frame;
      try {
        f = JSON.parse(String(ev.data));
      } catch {
        return;
      }
      if (!f || typeof f.type !== 'string') return;
      if (f.type === 'presence.self') attempt = 0;
      for (const l of [...listeners]) l(f);
    };
    sock.onclose = (e) => {
      if (stopped || ws !== sock) return;
      if (closeAction(e.code) === 'login') {
        navigate('/login?expired=1');
        return;
      }
      timer = setTimeout(reconnect, backoff(attempt++));
    };
    sock.onerror = () => {};
  };

  const reconnect = async () => {
    if (stopped) return;
    try {
      await me(); // renouvelle la session si besoin ; refus : gestionnaire de session perdue
    } catch (e) {
      if (stopped) return;
      if (e instanceof ApiError && e.status === 401) return;
      timer = setTimeout(reconnect, backoff(attempt++));
      return;
    }
    connect();
  };

  const activity = () => {
    const now = Date.now();
    if (!ws || ws.readyState !== WebSocket.OPEN || now - lastActivity < ACTIVITY_MIN_MS) return;
    lastActivity = now;
    ws.send(JSON.stringify({ type: 'activity', data: {} }));
  };
  send = (type, data) => {
    if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ type, data }));
  };
  window.addEventListener('pointerdown', activity);
  window.addEventListener('keydown', activity);
  window.addEventListener('pointermove', activity, { passive: true });

  connect();

  return () => {
    stopped = true;
    send = () => {};
    clearTimeout(timer);
    window.removeEventListener('pointerdown', activity);
    window.removeEventListener('keydown', activity);
    window.removeEventListener('pointermove', activity);
    const s = ws;
    ws = null;
    if (s) s.close();
  };
}
