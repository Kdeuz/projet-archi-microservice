import { LitElement, css, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import {
  ApiError, NetworkError, acceptRequest, block, blocks, cancelRequest, friendRequests, friends, openDm,
  refuseRequest, removeFriend, sendFriendRequest, unblock,
  type Block, type Friend, type FriendRequest,
} from '../lib/api.ts';
import { NETWORK_TEXT, actionErrorText, frameEffect, sentText, normalizeUsername, presenceLabel, requestErrorText } from '../lib/friends.ts';
import { DELETED_USER } from '../lib/dm.ts';
import { onFrame } from '../lib/live.ts';
import { usernameError } from '../lib/validation.ts';
import { sharedStyles } from '../styles/shared.ts';
import type { TextField } from './text-field.ts';
import './text-field.ts';
import './user-avatar.ts';

const DOT: Record<string, string> = {
  online: 'var(--success)', away: 'var(--warn)', dnd: 'var(--danger)', offline: 'var(--muted)',
};

/** Amis, demandes et blocages, avec présence en direct. */
@customElement('friends-panel')
export class FriendsPanel extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); max-width: 560px; width: 100%; }
      h2 { font-size: 18px; margin: var(--s5) 0 var(--s2); }
      form .btn { margin-top: var(--s3); width: auto; padding: 0 var(--s5); }
      ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--s2); }
      li { display: flex; align-items: center; gap: var(--s3); background: var(--surface); border-radius: var(--r-md); padding: var(--s2) var(--s3); }
      .who { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; font-weight: 600; }
      .pres { color: var(--muted); font-size: 13px; display: inline-flex; align-items: center; gap: 6px; }
      .dot { width: 10px; height: 10px; border-radius: 9999px; display: inline-block; }
      li .btn { width: auto; height: 32px; margin-top: 0; padding: 0 var(--s3); font-size: 13px; }
      .empty { color: var(--muted); font-size: 14px; margin: 0; }
    `,
  ];

  @state() private friendList: Friend[] = [];
  @state() private incoming: FriendRequest[] = [];
  @state() private outgoing: FriendRequest[] = [];
  @state() private blocked: Block[] = [];
  @state() private loading = true;
  @state() private loaded = false;
  @state() private loadError = '';
  @state() private message: { kind: 'ok' | 'err'; text: string } | null = null;
  @state() private pseudo = '';
  @state() private pseudoError = '';
  @state() private sending = false;
  @state() private busy = new Set<string>();

  private off?: () => void;
  private inFlight = false;
  private again = false;

  connectedCallback() {
    super.connectedCallback();
    this.off = onFrame((f) => {
      const eff = frameEffect(f, this.friendList);
      if (eff === 'reload') void this.reload();
      else if (eff) this.friendList = eff;
    });
    void this.reload();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.off?.();
  }

  /** Une seule recharge en vol ; une demande pendant ce temps est rejouée une fois. */
  private async reload() {
    if (this.inFlight) {
      this.again = true;
      return;
    }
    this.inFlight = true;
    try {
      do {
        this.again = false;
        try {
          const [f, r, b] = await Promise.all([friends(), friendRequests(), blocks()]);
          this.friendList = f.friends;
          this.incoming = r.incoming;
          this.outgoing = r.outgoing;
          this.blocked = b.blocks;
          this.loadError = '';
          this.loaded = true;
        } catch (e) {
          if (e instanceof ApiError && e.status === 401) return;
          this.loadError = e instanceof NetworkError ? NETWORK_TEXT : 'Impossible de charger tes amis.';
        }
      } while (this.again);
    } finally {
      this.inFlight = false;
      this.loading = false;
    }
  }

  private async send(e: Event) {
    e.preventDefault();
    if (this.sending) return;
    this.message = null;
    const name = normalizeUsername(this.pseudo);
    const err = usernameError(name);
    if (err) {
      this.pseudoError = err;
      return;
    }
    this.sending = true;
    try {
      const r = await sendFriendRequest(name);
      this.message = { kind: 'ok', text: sentText(name, r.status) };
      this.pseudo = '';
      await this.reload();
    } catch (x) {
      if (x instanceof ApiError && x.status === 401) return;
      this.message = { kind: 'err', text: requestErrorText(x) };
    } finally {
      this.sending = false;
    }
  }

  private async act(key: string, fn: () => Promise<unknown>, confirmText?: string, kind: 'request' | 'other' = 'other') {
    if (this.busy.has(key)) return;
    if (confirmText && !confirm(confirmText)) return;
    this.message = null;
    this.busy = new Set(this.busy).add(key);
    try {
      await fn();
    } catch (x) {
      if (x instanceof ApiError && x.status === 401) return;
      const text = actionErrorText(x, kind);
      this.message = text ? { kind: 'err', text } : null;
    } finally {
      const s = new Set(this.busy);
      s.delete(key);
      this.busy = s;
    }
    await this.reload();
  }

  private btn(key: string, label: string, fn: () => Promise<unknown>, confirmText?: string, kind: 'request' | 'other' = 'other') {
    return html`<button class="btn ghost" ?disabled=${this.busy.has(key)} @click=${() => this.act(key, fn, confirmText, kind)}>${label}</button>`;
  }

  private async openMessage(f: Friend) {
    const { conversation_id } = await openDm(f.user_id);
    this.dispatchEvent(new CustomEvent('open-dm', {
      bubbles: true, composed: true, detail: { conversationId: conversation_id, peerName: this.name(f.username) },
    }));
  }

  private name(u: string | null) {
    return u ?? DELETED_USER;
  }

  render() {
    if (this.loading) return html`<p class="empty" role="status"><span class="spin big"></span> Chargement…</p>`;
    return html`
      ${this.message
        ? html`<div class="alert ${this.message.kind === 'ok' ? 'ok' : 'err'}" role=${this.message.kind === 'ok' ? 'status' : 'alert'}>${this.message.text}</div>`
        : nothing}
      ${this.loadError
        ? html`<div class="alert err" role="alert">${this.loadError}
            <button class="btn ghost" style="width:auto;height:32px;margin:8px 0 0" @click=${() => this.reload()}>Réessayer</button></div>`
        : nothing}
      <form novalidate @submit=${this.send}>
        <text-field
          name="friend" label="Ajouter un ami" autocomplete="off" hint="Saisis son pseudo."
          .value=${this.pseudo} .error=${this.pseudoError}
          @field-input=${(e: Event) => { this.pseudo = (e.target as TextField).value; this.pseudoError = ''; }}
        ></text-field>
        <button class="btn" ?disabled=${this.sending}>
          ${this.sending ? html`<span class="spin"></span>Envoi…` : 'Envoyer la demande'}
        </button>
      </form>

      ${this.loaded ? html`      <h2>Demandes reçues</h2>
      ${this.incoming.length === 0
        ? html`<p class="empty">Aucune demande reçue.</p>`
        : html`<ul>${this.incoming.map((r) => html`<li>
            <span class="who">${this.name(r.username)}</span>
            ${this.btn(`a${r.friendship_id}`, 'Accepter', () => acceptRequest(r.friendship_id), undefined, 'request')}
            ${this.btn(`r${r.friendship_id}`, 'Refuser', () => refuseRequest(r.friendship_id), undefined, 'request')}
            ${this.btn(`b${r.friendship_id}`, 'Bloquer', () => block(r.user_id), `Bloquer ${this.name(r.username)} ?`)}
          </li>`)}</ul>`}

      <h2>Demandes envoyées</h2>
      ${this.outgoing.length === 0
        ? html`<p class="empty">Aucune demande envoyée.</p>`
        : html`<ul>${this.outgoing.map((r) => html`<li>
            <span class="who">${this.name(r.username)}</span>
            ${this.btn(`c${r.friendship_id}`, 'Annuler', () => cancelRequest(r.friendship_id), undefined, 'request')}
          </li>`)}</ul>`}

      <h2>Amis</h2>
      ${this.friendList.length === 0
        ? html`<p class="empty">Tu n'as pas encore d'ami.</p>`
        : html`<ul>${this.friendList.map((f) => html`<li>
            <user-avatar .fileId=${f.avatar_file_id} .size=${32}></user-avatar>
            <span class="who">${this.name(f.username)}</span>
            <span class="pres"><span class="dot" aria-hidden="true" style="background:${DOT[f.presence ?? ''] ?? 'transparent'};${f.presence ? '' : 'border:1px solid var(--muted)'}"></span>${presenceLabel(f.presence)}</span>
            ${this.btn(`m${f.user_id}`, 'Message', () => this.openMessage(f))}
            ${this.btn(`f${f.user_id}`, 'Retirer', () => removeFriend(f.user_id), `Retirer ${this.name(f.username)} de tes amis ?`)}
            ${this.btn(`k${f.user_id}`, 'Bloquer', () => block(f.user_id), `Bloquer ${this.name(f.username)} ?`)}
          </li>`)}</ul>`}

      <h2>Bloqués</h2>
      ${this.blocked.length === 0
        ? html`<p class="empty">Tu ne bloques personne.</p>`
        : html`<ul>${this.blocked.map((b) => html`<li>
            <span class="who">${this.name(b.username)}</span>
            ${this.btn(`u${b.user_id}`, 'Débloquer', () => unblock(b.user_id))}
          </li>`)}</ul>`}`  : nothing}
    `;
  }
}
