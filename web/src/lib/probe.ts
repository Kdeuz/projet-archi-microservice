import { sendLatencySamples, serverClock } from './api.ts';
import { onFrame } from './live.ts';

export interface Trial {
  rtt: number;
  offset: number;
}

/** Écart de l'essai au plus court aller-retour (AD-35). */
export function bestOffset(trials: Trial[]): number {
  return trials.reduce((a, b) => (b.rtt < a.rtt ? b : a)).offset;
}

/** Latence = heure locale corrigée − `created_at`. */
export function latencyMs(createdAt: string, now: number, offset: number): number {
  return Math.round(now + offset - Date.parse(createdAt));
}

type Sample = { message_id: string; latency_ms: number };

async function measure(): Promise<number | null> {
  try {
    const trials: Trial[] = [];
    for (let i = 0; i < 3; i++) {
      const t0 = Date.now();
      const { now } = await serverClock();
      const t1 = Date.now();
      trials.push({ rtt: t1 - t0, offset: Date.parse(now) - (t0 + t1) / 2 });
    }
    return bestOffset(trials);
  } catch {
    return null;
  }
}

/** Sonde OKR-1 : un `message.created` d'autrui sur dix, lot d'au plus 50 par minute. */
export function startProbe(myId: string): () => void {
  let offset: number | null = null;
  let queue: Sample[] = [];
  let count = 0;

  const off = onFrame((f) => {
    if (f.type === 'presence.self') {
      void measure().then((o) => {
        if (o !== null) offset = o;
      });
    } else if (f.type === 'message.created' && offset !== null) {
      const m = f.data.message as { id: string; author_id: string | null; created_at: string } | undefined;
      if (!m || m.author_id === myId || ++count % 10 !== 0 || queue.length >= 50) return;
      queue.push({ message_id: m.id, latency_ms: latencyMs(m.created_at, Date.now(), offset) });
    }
  });

  const timer = setInterval(() => {
    const batch = queue;
    queue = [];
    if (batch.length) sendLatencySamples(batch).catch(() => {});
  }, 60_000);

  return () => {
    off();
    clearInterval(timer);
  };
}
