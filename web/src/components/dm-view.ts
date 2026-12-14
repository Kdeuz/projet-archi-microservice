import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import {
  ApiError, NetworkError, changes, deleteMessage, editMessage, messagesPage, sendMessage, type Message,
} from '../lib/api.ts';
import { merge, messageErrorText, seqAction } from '../lib/dm.ts';
import { NETWORK_TEXT } from '../lib/friends.ts';
import { onFrame } from '../lib/live.ts';
import { sharedStyles } from '../styles/shared.ts';

const PAGE = 50;
const POLL_MS = 60_000;

/** Un MP ouvert : historique, envoi, édition, suppression, trames et rattrapage. */
@customElement('dm-view')
export class DmView extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); width: 100%; max-width: 720px; display: flex; flex-direction: column; height: calc(100vh - 2 * var(--s5)); }
      header { display: flex; align-items: center; gap: var(--s3); margin-bottom: var(--s3); }
      header h2 { margin: 0; font-size: 18px; }
      .btn.small { width: auto; height: 32px; margin: 0; padding: 0 var(--s3); font-size: 13px; }
      .list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: var(--s2); }
      .msg { background: var(--surface); border-radius: var(--r-md); padding: var(--s2) var(--s3); }
      .msg.mine { align-self: flex-end; }
      .content { white-space: pre-wrap; overflow-wrap: anywhere; }
      .content.gone { font-style: italic; color: var(--muted); }
      .meta { color: var(--muted); font-size: 12px; }
      .actions { display: flex; gap: var(--s2); margin-top: 4px; }
      form { display: flex; gap: var(--s2); margin-top: var(--s3); align-items: flex-end; }
      textarea { flex: 1; min-height: 44px; resize: none; background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-md); padding: var(--s2) var(--s3); font: inherit; }
      form .btn { width: auto; margin: 0; padding: 0 var(--s5); }
    `,
  ];

  @property() conversationId = '';
  @property() peerName = '';
  @property() myId = '';

  @state() private messages: Message[] = [];
  @state() private hasMore = false;
  @state() private loading = true;
  @state() private loadError = '';
  @state() private error = '';
  @state() private text = '';
  @state() private sending = false;

  private v = 0;
  private key: string | null = null;
  private lastId = '';
  private off?: () => void;
  private timer?: ReturnType<typeof setInterval>;

  connectedCallback() {
    super.connectedCallback();
    this.off = onFrame((f) => {
      if (f.type === 'presence.self') return void this.catchUp();
      if (f.type !== 'message.created' && f.type !== 'message.updated') return;
      if (f.data.conversation_id !== this.conversationId) return;
      const s = f.data.seq as number;
      switch (seqAction(this.v, s)) {
        case 'apply':
          this.messages = merge(this.messages, [f.data.message as Message]);
          this.v = s;
          break;
        case 'resync':
          void this.catchUp();
      }
    });
    addEventListener('focus', this.catchUp);
    this.timer = setInterval(this.catchUp, POLL_MS);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.off?.();
    removeEventListener('focus', this.catchUp);
    clearInterval(this.timer);
  }

  protected willUpdate(changed: PropertyValues) {
    if (changed.has('conversationId')) {
      this.messages = [];
      this.v = 0;
      this.key = null;
      this.text = '';
      this.error = '';
      void this.loadLast();
    }
  }

  protected updated() {
    const last = this.messages.at(-1)?.id ?? '';
    if (last !== this.lastId) {
      this.lastId = last;
      const list = this.renderRoot.querySelector('.list');
      if (list) list.scrollTop = list.scrollHeight;
    }
  }

  /** `sync` : rattrapage après le chargement, sauf quand `catchUp` recharge lui-même. */
  private async loadLast(sync = true) {
    const id = this.conversationId;
    let ok = false;
    this.loading = true;
    this.loadError = '';
    try {
      const r = await messagesPage(id);
      if (id !== this.conversationId) return;
      this.messages = merge(this.messages, r.messages);
      this.v = Math.max(this.v, r.seq);
      this.hasMore = r.messages.length >= PAGE;
      ok = true;
    } catch (e) {
      if (id !== this.conversationId) return;
      this.loadError = e instanceof NetworkError ? NETWORK_TEXT : 'Impossible de charger les messages.';
    } finally {
      if (id === this.conversationId) this.loading = false;
    }
    if (ok && sync) await this.catchUp();
  }

  private async older() {
    const id = this.conversationId;
    const before = this.messages[0]?.seq;
    this.loadError = '';
    try {
      const r = await messagesPage(id, before);
      if (id !== this.conversationId) return;
      this.messages = merge(this.messages, r.messages);
      this.hasMore = r.messages.length >= PAGE;
    } catch (e) {
      this.loadError = e instanceof NetworkError ? NETWORK_TEXT : 'Impossible de charger les messages.';
    }
  }

  /** Rattrapage ; un échec reste muet, le déclencheur suivant réessaie. */
  private catchUp = async () => {
    const id = this.conversationId;
    if (!id || this.loading) return;
    try {
      const r = await changes(id, this.v);
      if (id !== this.conversationId) return;
      if (r.reset) {
        this.messages = [];
        this.v = r.seq;
        await this.loadLast(false);
        return;
      }
      this.messages = merge(this.messages, r.messages);
      this.v = Math.max(this.v, r.seq);
    } catch {
      // silence
    }
  };

  private async run(fn: () => Promise<Message | void>) {
    this.error = '';
    try {
      const m = await fn();
      if (m) this.messages = merge(this.messages, [m]);
      return true;
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) this.error = messageErrorText(e);
      return false;
    }
  }

  private async send() {
    if (this.sending || !this.text.trim()) return;
    this.sending = true;
    this.key ??= crypto.randomUUID();
    const key = this.key;
    const content = this.text;
    try {
      this.error = '';
      const m = await sendMessage(this.conversationId, content, key);
      this.messages = merge(this.messages, [m]);
      if (this.text === content) this.text = '';
      this.key = null;
    } catch (e) {
      if (e instanceof ApiError && e.status >= 400 && e.status < 500) this.key = null;
      if (!(e instanceof ApiError && e.status === 401)) this.error = messageErrorText(e);
    } finally {
      this.sending = false;
    }
  }

  private edit(m: Message) {
    const content = prompt('Modifier ton message', m.content ?? '');
    if (content === null) return;
    void this.run(() => editMessage(this.conversationId, m.id, content));
  }

  private erase(m: Message) {
    if (!confirm('Supprimer ce message ?')) return;
    void this.run(async () => {
      await deleteMessage(this.conversationId, m.id);
      return { ...m, state: 'deleted', content: null, last_change_seq: m.last_change_seq + 1 } as Message;
    });
  }

  private onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void this.send();
    }
  }

  private row(m: Message) {
    const gone = m.state === 'deleted';
    const mine = m.author_id === this.myId;
    return html`<div class="msg ${mine ? 'mine' : ''}">
      <div class="content ${gone ? 'gone' : ''}">${gone ? 'Message supprimé' : m.content}${m.state === 'edited' ? html` <span class="meta">(modifié)</span>` : nothing}</div>
      ${mine && !gone
        ? html`<div class="actions">
            <button class="btn ghost small" @click=${() => this.edit(m)}>Modifier</button>
            <button class="btn ghost small" @click=${() => this.erase(m)}>Supprimer</button>
          </div>`
        : nothing}
    </div>`;
  }

  render() {
    return html`
      <header>
        <button class="btn ghost small" @click=${() => this.dispatchEvent(new CustomEvent('close-dm', { bubbles: true, composed: true }))}>Retour</button>
        <h2>${this.peerName}</h2>
      </header>
      ${this.loadError
        ? html`<div class="alert err" role="alert">${this.loadError}
            <button class="btn ghost small" style="margin-top:8px" @click=${() => (this.messages.length ? this.older() : this.loadLast())}>Réessayer</button></div>`
        : nothing}
      <div class="list">
        ${this.loading ? html`<p role="status"><span class="spin big"></span> Chargement…</p>` : nothing}
        ${this.hasMore ? html`<button class="btn ghost small" style="align-self:center" @click=${this.older}>Messages plus anciens</button>` : nothing}
        ${this.messages.map((m) => this.row(m))}
      </div>
      ${this.error ? html`<div class="alert err" role="alert" style="margin:8px 0 0">${this.error}</div>` : nothing}
      <form @submit=${(e: Event) => { e.preventDefault(); void this.send(); }}>
        <textarea aria-label="Ton message" rows="1" .value=${this.text}
          @input=${(e: Event) => { this.text = (e.target as HTMLTextAreaElement).value; this.key = null; }}
          @keydown=${this.onKey}></textarea>
        <button class="btn" ?disabled=${this.sending || !this.text.trim()}>Envoyer</button>
      </form>
    `;
  }
}
