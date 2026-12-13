// Client d'`identity` (`/api/identity`). Aucun jeton n'est lu : les cookies sont httpOnly.
export const BASE = '/api/identity';

export interface FieldError {
  field?: string;
  code: string;
}

export class ApiError extends Error {
  status: number;
  code: string;
  errors: FieldError[];
  retryAfter: number | null;
  canResend: boolean;

  constructor(status: number, code: string, errors: FieldError[], retryAfter: number | null, canResend: boolean) {
    super(code);
    this.status = status;
    this.code = code;
    this.errors = errors;
    this.retryAfter = retryAfter;
    this.canResend = canResend;
  }
}

/** Réseau coupé : `fetch` a levé une exception. */
export class NetworkError extends Error {
  constructor() {
    super('network');
  }
}

export interface Me {
  id: string;
  email: string;
  username: string;
  avatar_file_id: string | null;
  chosen_presence: string;
}

type Fetch = typeof fetch;
let doFetch: Fetch = (...args) => globalThis.fetch(...args);
let refreshing: Promise<void> | null = null;
let onSessionLost: () => void = () => {};

/** Pour les tests. */
export function setFetch(f: Fetch): void {
  doFetch = f;
  refreshing = null;
}

/** Appelé quand le renouvellement est refusé. */
export function setSessionLostHandler(f: () => void): void {
  onSessionLost = f;
}

async function raw(method: string, path: string, body?: unknown): Promise<Response> {
  const init: RequestInit = { method, credentials: 'same-origin', headers: {} };
  if (body !== undefined) {
    (init.headers as Record<string, string>)['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  try {
    return await doFetch(BASE + path, init);
  } catch {
    throw new NetworkError();
  }
}

async function toError(res: Response): Promise<ApiError> {
  let data: { code?: string; errors?: FieldError[]; can_resend?: boolean } = {};
  try {
    data = await res.json();
  } catch {
    // corps absent ou illisible
  }
  const header = res.headers.get('Retry-After');
  const seconds = header === null ? NaN : Number(header);
  return new ApiError(
    res.status,
    data.code ?? 'unknown',
    Array.isArray(data.errors) ? data.errors : [],
    Number.isFinite(seconds) ? seconds : null,
    data.can_resend === true,
  );
}

async function refresh(): Promise<void> {
  const res = await raw('POST', '/sessions/refresh');
  if (!res.ok) throw await toError(res);
}

/** Un seul renouvellement à la fois, partagé par les appels concurrents. */
function sharedRefresh(): Promise<void> {
  if (!refreshing) {
    refreshing = refresh().finally(() => {
      refreshing = null;
    });
  }
  return refreshing;
}

async function call<T>(method: string, path: string, body?: unknown, retry = true): Promise<T> {
  let res = await raw(method, path, body);
  if (res.status === 401 && retry) {
    const err = await toError(res);
    if (err.code === 'unauthenticated') {
      try {
        await sharedRefresh();
      } catch (e) {
        if (e instanceof ApiError) {
          onSessionLost();
          throw err;
        }
        throw e;
      }
      res = await raw(method, path, body);
    } else {
      throw err;
    }
  }
  if (!res.ok) throw await toError(res);
  if (res.status === 204 || res.status === 202) return undefined as T;
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

export const register = (email: string, username: string, password: string) =>
  call<void>('POST', '/accounts', { email, username, password }, false);
export const verifyAccount = (token: string) => call<void>('POST', '/accounts/verify', { token }, false);
export const resendVerification = (email: string) =>
  call<void>('POST', '/verification-emails', { email }, false);
export const login = (identifier: string, password: string) =>
  call<void>('POST', '/sessions', { identifier, password }, false);
export const logout = () => call<void>('DELETE', '/sessions/current');
export const me = () => call<Me>('GET', '/me');
