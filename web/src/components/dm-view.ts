import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import {
  ApiError, NetworkError, changes, deleteMessage, editMessage, markRead, messagesPage, removeMessage, sendMessage, spaceImageUrl,
  type Member, type Message, type ReadMarker, type Space,
} from '../lib/api.ts';
import { activeTypers, authorLabel, bumpMarker, memberName, readDue, seenBy, typingDue, typingText } from '../lib/group.ts';
import { merge, messageErrorText, seenId, seqAction } from '../lib/dm.ts';
import { NETWORK_TEXT } from '../lib/friends.ts';
import { onFrame, sendFrame } from '../lib/live.ts';
import { sharedStyles } from '../styles/shared.ts';
import './group-panel.ts';

const PAGE = 50;
const POLL_MS = 60_000;
const TYPING_SHOW_MS = 5000;

export interface GroupInfo {
  space: Space;
  members: Member[];
}

/** Un MP ouvert : historique, envoi, édition, suppression, trames et rattrapage. */
@customElement('dm-view')
export class DmView extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); width: 100%; max-width: 720px; display: flex; flex-direction: column; height: calc(100vh - 2 * var(--s5)); }
      header { display: flex; align-items: center; gap: var(--s3); margin-bottom: var(--s3); }
      header h2 { margin: 0; font-size: 18px; flex: 1; }
      header img { width: 32px; height: 32px; border-radius: 9999px; object-fit: cover; }
      .btn.small { width: auto; height: 32px; margin: 0; padding: 0 var(--s3); font-size: 13px; }
      .list { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: var(--s2); }
      .msg { background: var(--surface); border-radius: var(--r-md); padding: var(--s2) var(--s3); }
      .msg.mine { align-self: flex-end; }
      .content { white-space: pre-wrap; overflow-wrap: anywhere; }
      .content.gone { font-style: italic; color: var(--muted); }
      .author { font-size: 12px; font-weight: 700; color: var(--muted); margin-bottom: 2px; }
      .seen { font-size: 12px; color: var(--muted); margin-top: 2px; }
      .typing { font-size: 13px; color: var(--muted); min-height: 18px; margin-top: var(--s2); }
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
  @property({ type: Boolean }) channel = false;
  @property({ attribute: false }) group: GroupInfo | null = null;
  @property({ attribute: false }) markers: ReadMarker[] = [];

  @state() private messages: Message[] = [];
  @state() private hasMore = false;
  @state() private loading = true;
  @state() private loadError = '';
  @state() private error = '';
  @state() private text = '';
  @state() private sending = false;
  @state() private panel = false;

  private pos = new Map<string, number>();
  private typers = new Map<string, number>();
  private lastTypingSent = 0;
  private lastRead = 0;
  private v = 0;
  private key: string | null = null;
  private lastId = '';
  private off?: () => void;
  private timer?: ReturnType<typeof setInterval>;

  connectedCallback() {
    super.connectedCallback();
    this.off = onFrame((f) => {
      if (f.type === 'presence.self') return void this.catchUp();
      if (f.data.conversation_id === this.conversationId) {
        if (f.type === 'read_marker.updated') {
          this.bump(f.data.user_id as string, f.data.last_read_seq as number);
          return;
        }
        if (f.type === 'typing.started') {
          const u = f.data.user_id as string;
          if (u === this.myId) return;
          this.typers.set(u, Date.now() + TYPING_SHOW_MS);
          setTimeout(() => this.requestUpdate(), TYPING_SHOW_MS + 50);
          this.requestUpdate();
          return;
        }
        if (f.type === 'message.created') {
          const a = (f.data.message as Message).author_id;
          if (a && this.typers.delete(a)) this.requestUpdate();
        }
      }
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
    addEventListener('focus', this.read);
    this.timer = setInterval(this.catchUp, POLL_MS);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.off?.();
    removeEventListener('focus', this.catchUp);
    removeEventListener('focus', this.read);
    clearInterval(this.timer);
  }

  protected willUpdate(changed: PropertyValues) {
    if (changed.has('conversationId')) {
      this.panel = false;
      this.messages = [];
      this.v = 0;
      this.key = null;
      this.text = '';
      this.error = '';
      this.pos = new Map();
      this.typers = new Map();
      this.lastTypingSent = 0;
      this.lastRead = 0;
      void this.loadLast();
    }
    if (changed.has('markers') || changed.has('conversationId')) {
      for (const m of this.markers) this.bump(m.user_id, m.last_read_seq, false);
    }
  }

  private bump(user: string, seq: number, render = true) {
    if (bumpMarker(this.pos, user, seq) && render) this.requestUpdate();
  }

  /** Marque lu jusqu'à V : onglet visible, V plus grand que le dernier envoi. */
  private read = () => {
    if (!this.conversationId || this.panel) return;
    const v = this.v;
    if (!readDue(document.visibilityState === 'visible', v, this.lastRead)) return;
    const prev = this.lastRead;
    const id = this.conversationId;
    this.lastRead = v;
    markRead(id, v).catch(() => {
      if (id === this.conversationId && this.lastRead === v) this.lastRead = prev;
    });
  };

  protected updated() {
    this.read();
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

  private retire(m: Message) {
    if (!confirm("Retirer ce message pour tout le groupe ?")) return;
    void this.run(async () => {
      await removeMessage(this.conversationId, m.id);
      return { ...m, state: 'removed', content: null, last_change_seq: m.last_change_seq + 1 } as Message;
    });
  }

  private typed() {
    const now = Date.now();
    if (!typingDue(now, this.lastTypingSent)) return;
    this.lastTypingSent = now;
    sendFrame('typing', { conversation_id: this.conversationId });
  }

  private typingNames(): string[] {
    return activeTypers(this.typers, Date.now()).map((u) => this.group ? memberName(this.group.members, u) : this.peerName);
  }

  private onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void this.send();
    }
  }

  private row(m: Message, seenMsg: string | null) {
    const removed = m.state === 'removed';
    const gone = m.state === 'deleted' || removed;
    const mine = m.author_id === this.myId;
    const g = this.group;
    const author = authorLabel(m, this.myId, g?.members ?? null);
    const seen = g ? seenBy(this.pos, m, new Set(g.members.map((x) => x.user_id))) : 0;
    const label = removed ? "Message retiré par l'admin" : 'Message supprimé';
    return html`<div class="msg ${mine ? 'mine' : ''}">
      ${author !== null ? html`<div class="author">${author}</div>` : nothing}
      <div class="content ${gone ? 'gone' : ''}">${gone ? label : m.content}${m.state === 'edited' ? html` <span class="meta">(modifié)</span>` : nothing}</div>
      ${mine && !gone
        ? html`<div class="actions">
            <button class="btn ghost small" @click=${() => this.edit(m)}>Modifier</button>
            <button class="btn ghost small" @click=${() => this.erase(m)}>Supprimer</button>
          </div>`
        : nothing}
      ${g && g.space.group?.admin_id === this.myId && !mine && !gone
        ? html`<div class="actions"><button class="btn ghost small" @click=${() => this.retire(m)}>Retirer</button></div>`
        : nothing}
      ${this.channel ? nothing
        : g ? (seen > 0 ? html`<div class="seen">Vu par ${seen}</div>` : nothing)
        : m.id === seenMsg ? html`<div class="seen">Vu</div>` : nothing}
    </div>`;
  }

  render() {
    const g = this.group;
    const bg = g?.space.background_file_id;
    const icon = g?.space.icon_file_id;
    return html`
      <header>
        <button class="btn ghost small" @click=${() => this.dispatchEvent(new CustomEvent('close-dm', { bubbles: true, composed: true }))}>Retour</button>
        ${icon ? html`<img src=${spaceImageUrl(icon)} alt="" />` : nothing}
        <h2>${this.peerName}</h2>
        ${g && !this.channel ? html`<button class="btn ghost small" @click=${() => { this.panel = !this.panel; this.lastId = ''; }}>${this.panel ? 'Discussion' : 'Membres'}</button>` : nothing}
      </header>
      ${g && this.panel && !this.channel
        ? html`<group-panel .group=${g} .myId=${this.myId}></group-panel>`
        : this.renderChat(bg)}
    `;
  }

  private renderChat(bg: string | null | undefined) {
    const seenMsg = this.group ? null : seenId(this.messages, this.pos, this.myId);
    return html`
      ${this.loadError
        ? html`<div class="alert err" role="alert">${this.loadError}
            <button class="btn ghost small" style="margin-top:8px" @click=${() => (this.messages.length ? this.older() : this.loadLast())}>Réessayer</button></div>`
        : nothing}
      <div class="list" style=${bg ? `background-image:url(${spaceImageUrl(bg)});background-size:cover;background-position:center` : ''}>
        ${this.loading ? html`<p role="status"><span class="spin big"></span> Chargement…</p>` : nothing}
        ${this.hasMore ? html`<button class="btn ghost small" style="align-self:center" @click=${this.older}>Messages plus anciens</button>` : nothing}
        ${this.messages.map((m) => this.row(m, seenMsg))}
      </div>
      ${this.error ? html`<div class="alert err" role="alert" style="margin:8px 0 0">${this.error}</div>` : nothing}
      <div class="typing" role="status">${typingText(this.typingNames())}</div>
      <form @submit=${(e: Event) => { e.preventDefault(); void this.send(); }}>
        <textarea aria-label="Ton message" rows="1" .value=${this.text}
          @input=${(e: Event) => { this.text = (e.target as HTMLTextAreaElement).value; this.key = null; this.typed(); }}
          @keydown=${this.onKey}></textarea>
        <button class="btn" ?disabled=${this.sending || !this.text.trim()}>Envoyer</button>
      </form>
    `;
  }
}
