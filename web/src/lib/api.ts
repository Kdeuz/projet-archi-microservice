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

async function raw(method: string, url: string, body?: unknown, headers: Record<string, string> = {}): Promise<Response> {
  const init: RequestInit = { method, credentials: 'same-origin', headers: { ...headers } };
  if (body instanceof Blob) {
    init.body = body;
  } else if (body !== undefined) {
    (init.headers as Record<string, string>)['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body);
  }
  try {
    return await doFetch(url, init);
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
  const res = await raw('POST', BASE + '/sessions/refresh');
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

/** Appelle, renouvelle la session sur `401 unauthenticated`, lève `ApiError` hors 2xx. Rend la réponse. */
async function send(method: string, path: string, body?: unknown, retry = true, headers?: Record<string, string>): Promise<Response> {
  let res = await raw(method, path, body, headers);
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
      res = await raw(method, path, body, headers);
    } else {
      throw err;
    }
  }
  if (!res.ok) throw await toError(res);
  return res;
}

async function call<T>(method: string, path: string, body?: unknown, retry = true, headers?: Record<string, string>): Promise<T> {
  const res = await send(method, path, body, retry, headers);
  if (res.status === 204) return undefined as T;
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

export const register = (email: string, username: string, password: string) =>
  call<void>('POST', BASE + '/accounts', { email, username, password }, false);
export const verifyAccount = (token: string) => call<void>('POST', BASE + '/accounts/verify', { token }, false);
export const resendVerification = (email: string) =>
  call<void>('POST', BASE + '/verification-emails', { email }, false);
export const login = (identifier: string, password: string) =>
  call<void>('POST', BASE + '/sessions', { identifier, password }, false);
export const logout = () => call<void>('DELETE', BASE + '/sessions/current');
export const me = () => call<Me>('GET', BASE + '/me');
export const requestPasswordReset = (email: string) =>
  call<void>('POST', BASE + '/password-resets', { email }, false);
export const setPassword = (token: string, newPassword: string) =>
  call<void>('POST', BASE + '/passwords', { token, new_password: newPassword }, false);
export const confirmEmailChange = (token: string) =>
  call<void>('POST', BASE + '/email-changes/confirm', { token }, false);
export const setPresence = (status: Presence) => call<void>('PUT', BASE + '/me/presence', { status });
export const requestPasswordChange = () => call<void>('POST', BASE + '/me/password-changes');
export const requestEmailChange = (newEmail: string) =>
  call<void>('POST', BASE + '/me/email-changes', { new_email: newEmail });
export const changeUsername = (username: string) => call<Me>('PATCH', BASE + '/me', { username });
export interface AvatarTicket {
  ticket: string;
  upload_url: string;
  expires_at: string;
}
export const avatarTicket = () => call<AvatarTicket>('POST', BASE + '/me/avatar-upload-tickets');

/** Envoie le fichier brut à `upload_url` (billet à usage unique : pas de renouvellement de session). */
export async function uploadFile(url: string, file: Blob): Promise<{ file_id: string }> {
  let res: Response;
  try {
    res = await doFetch(url, { method: 'POST', credentials: 'same-origin', body: file });
  } catch {
    throw new NetworkError();
  }
  if (!res.ok) throw await toError(res);
  return (await res.json()) as { file_id: string };
}

export type ExportStatus = 'requested' | 'assembling' | 'ready' | 'failed' | 'expired';
export interface AccountExport {
  export_id: string;
  status: ExportStatus;
  requested_at: string;
  deadline_at: string;
}
export const requestExport = () => call<{ export_id: string; deadline_at: string }>('POST', BASE + '/me/exports');
export const listExports = () => call<{ exports: AccountExport[] }>('GET', BASE + '/me/exports');
/** Suit la redirection `302` vers le média (même origine) et rend le ZIP. */
export async function downloadExport(id: string): Promise<Blob> {
  const res = await send('GET', `${BASE}/me/exports/${encodeURIComponent(id)}/download`);
  return res.blob();
}
export const deleteAccount = (password: string) => call<void>('DELETE', BASE + '/me', { password });

export const DEFAULT_AVATAR = '/avatar-defaut.svg';
export const avatarUrl = (fileId: string | null | undefined) =>
  fileId ? `/api/media/avatars/${encodeURIComponent(fileId)}` : DEFAULT_AVATAR;

// Client de `core` (`/api/core`).
export const CORE = '/api/core';

export type Presence = 'online' | 'away' | 'dnd' | 'offline';
export interface Friend {
  user_id: string;
  username: string | null;
  avatar_file_id: string | null;
  presence: Presence | null;
  since: string;
}
export interface FriendRequest {
  friendship_id: string;
  user_id: string;
  username: string | null;
  status: string;
  created_at: string;
}
export interface Block {
  user_id: string;
  username: string | null;
  since: string;
}

export const friends = () => call<{ friends: Friend[] }>('GET', CORE + '/friends');
export const friendRequests = () =>
  call<{ incoming: FriendRequest[]; outgoing: FriendRequest[] }>('GET', CORE + '/friend-requests');

/** `201` : demande envoyée ; `200` : demande croisée, amitié acceptée. */
export async function sendFriendRequest(username: string): Promise<FriendRequest> {
  return call<FriendRequest>('POST', CORE + '/friend-requests', { username });
}
export const acceptRequest = (id: string) =>
  call<FriendRequest>('POST', `${CORE}/friend-requests/${encodeURIComponent(id)}/accept`);
export const refuseRequest = (id: string) =>
  call<void>('POST', `${CORE}/friend-requests/${encodeURIComponent(id)}/refuse`);
export const cancelRequest = (id: string) =>
  call<void>('DELETE', `${CORE}/friend-requests/${encodeURIComponent(id)}`);
export const removeFriend = (userId: string) =>
  call<void>('DELETE', `${CORE}/friends/${encodeURIComponent(userId)}`);
export const blocks = () => call<{ blocks: Block[] }>('GET', CORE + '/blocks');
export const block = (userId: string) => call<void>('PUT', `${CORE}/blocks/${encodeURIComponent(userId)}`);
export const unblock = (userId: string) => call<void>('DELETE', `${CORE}/blocks/${encodeURIComponent(userId)}`);

export interface Message {
  id: string;
  conversation_id: string;
  seq: number;
  last_change_seq: number;
  author_id: string | null;
  state: 'sent' | 'edited' | 'deleted' | 'removed';
  content: string | null;
  created_at: string;
  edited_at: string | null;
  deleted_at: string | null;
}
export interface Conversation {
  conversation_id: string;
  kind: string;
  seq: number;
  peer?: { user_id: string | null; username: string | null; avatar_file_id: string | null };
  space_id?: string;
  read_markers?: ReadMarker[];
  last_message: Message | null;
}
export interface ReadMarker {
  user_id: string;
  last_read_seq: number;
}
export interface Space {
  space_id: string;
  kind: string;
  name: string | null;
  icon_file_id: string | null;
  background_file_id: string | null;
  conversation_id: string | null;
  member_count: number;
  group?: { admin_id: string; add_policy: string };
  server?: { owner_id: string };
}
export interface Member {
  space_id: string;
  user_id: string;
  username: string | null;
  avatar_file_id: string | null;
  nickname: string | null;
  is_admin: boolean;
  is_owner?: boolean;
  joined_at: string;
  presence?: Presence | null;
}

const conv = (id: string) => `${CORE}/conversations/${encodeURIComponent(id)}`;

export const openDm = (userId: string) => call<{ conversation_id: string }>('POST', CORE + '/dms', { user_id: userId });
export const conversations = () => call<{ conversations: Conversation[] }>('GET', CORE + '/conversations');
/** Plus récents d'abord. */
export const messagesPage = (id: string, beforeSeq?: number) =>
  call<{ messages: Message[]; seq: number }>(
    'GET',
    `${conv(id)}/messages${beforeSeq === undefined ? '' : `?before_seq=${beforeSeq}`}`,
  );
export const changes = (id: string, afterSeq: number) =>
  call<{ seq: number; reset: boolean; messages: Message[] }>('GET', `${conv(id)}/changes?after_seq=${afterSeq}`);
export const sendMessage = (id: string, content: string, key: string) =>
  call<Message>('POST', `${conv(id)}/messages`, { content }, true, { 'Idempotency-Key': key });
export const editMessage = (id: string, messageId: string, content: string) =>
  call<Message>('PATCH', `${conv(id)}/messages/${encodeURIComponent(messageId)}`, { content });
export const deleteMessage = (id: string, messageId: string) =>
  call<void>('DELETE', `${conv(id)}/messages/${encodeURIComponent(messageId)}`);
export const serverClock = () => call<{ now: string }>('GET', CORE + '/clock');
export const sendLatencySamples = (samples: { message_id: string; latency_ms: number }[]) =>
  call<void>('POST', CORE + '/latency-samples', { samples });

export const createGroup = (memberIds: string[], name: string | null) =>
  call<Space>('POST', CORE + '/groups', { member_ids: memberIds, name });
export const spaces = () => call<{ spaces: Space[] }>('GET', CORE + '/spaces');
export const spaceMembers = (spaceId: string) =>
  call<{ members: Member[] }>('GET', `${CORE}/spaces/${encodeURIComponent(spaceId)}/members`);
export const markRead = (id: string, seq: number) => call<void>('PUT', `${conv(id)}/read-marker`, { seq });
export const removeMessage = (id: string, messageId: string) =>
  call<void>('POST', `${conv(id)}/messages/${encodeURIComponent(messageId)}/removal`);

const sp = (id: string) => `${CORE}/spaces/${encodeURIComponent(id)}`;
export type ImageSlot = 'icon' | 'background';
export interface ImageTicket {
  ticket: string;
  upload_url: string;
  expires_at: string;
}

export const setAddPolicy = (spaceId: string, addPolicy: string) =>
  call<Space>('PATCH', `${CORE}/groups/${encodeURIComponent(spaceId)}`, { add_policy: addPolicy });
export const transferAdmin = (spaceId: string, userId: string) =>
  call<Space>('PUT', `${CORE}/groups/${encodeURIComponent(spaceId)}/admin`, { user_id: userId });
export const updateSpace = (
  spaceId: string,
  patch: { name?: string | null; icon_file_id?: string | null; background_file_id?: string | null },
) => call<Space>('PATCH', sp(spaceId), patch);
export const imageTicket = (spaceId: string, slot: ImageSlot) =>
  call<ImageTicket>('POST', `${sp(spaceId)}/image-upload-tickets`, { slot });
/** Le billet authentifie l'envoi : pas de renouvellement de session. */
export const uploadImage = (url: string, blob: Blob) => call<{ file_id: string }>('POST', url, blob, false);
export const addMember = (spaceId: string, userId: string) =>
  call<Member>('POST', `${sp(spaceId)}/members`, { user_id: userId });
export const excludeMember = (spaceId: string, userId: string) =>
  call<void>('DELETE', `${sp(spaceId)}/members/${encodeURIComponent(userId)}`);
export const leaveSpace = (spaceId: string, successorId?: string) =>
  call<void>(
    'DELETE',
    `${sp(spaceId)}/members/me${successorId ? `?successor_id=${encodeURIComponent(successorId)}` : ''}`,
  );
export const setNickname = (spaceId: string, userId: string, nickname: string | null) =>
  call<Member>('PUT', `${sp(spaceId)}/members/${encodeURIComponent(userId)}/nickname`, { nickname });
export const spaceImageUrl = (fileId: string) => `/api/media/space-images/${encodeURIComponent(fileId)}`;

export interface Category {
  category_id: string;
  space_id: string;
  name: string;
  position: number;
}
export interface Channel {
  conversation_id: string;
  space_id: string;
  name: string;
  category_id: string | null;
  position: number;
}
export interface ServerLayout {
  space_id: string;
  categories: Category[];
  channels: Channel[];
}
export interface ChannelRead {
  conversation_id: string;
  seq: number;
  last_read_seq: number;
}
export interface Invite {
  code: string;
  space_id: string;
  creator_id: string | null;
  created_at: string;
  expires_at: string | null;
  max_uses: number | null;
  uses: number;
}
export interface InvitePreview {
  code: string;
  expires_at: string | null;
  space: { space_id: string; name: string; icon_file_id: string | null; member_count: number };
  is_member: boolean;
}

export const createServer = (name: string) => call<Space>('POST', CORE + '/servers', { name });
export const serverChannels = (id: string) =>
  call<{ layout: ServerLayout; channels: ChannelRead[] }>('GET', `${CORE}/servers/${encodeURIComponent(id)}/channels`);
export const createInvite = (id: string, maxAgeSeconds: number | null, maxUses: number | null) =>
  call<Invite>('POST', `${CORE}/servers/${encodeURIComponent(id)}/invites`, { max_age_seconds: maxAgeSeconds, max_uses: maxUses });
export const invitePreview = (code: string) =>
  call<InvitePreview>('GET', `${CORE}/invites/${encodeURIComponent(code)}`);
/** `201` : entré ; `200` : déjà membre. Les deux mènent au serveur. */
export const acceptInvite = (code: string) =>
  call<Space>('POST', `${CORE}/invites/${encodeURIComponent(code)}/accept`);
