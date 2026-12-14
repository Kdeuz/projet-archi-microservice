import { LitElement, css, html } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, NetworkError, conversations, logout, spaceMembers, spaces, type Conversation, type Member, type Presence, type Space } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import { onFrame, startLive } from '../lib/live.ts';
import { dmConversations, previewText } from '../lib/dm.ts';
import { applyPresence, groupTitle, homeFrameEffect } from '../lib/group.ts';
import { startProbe } from '../lib/probe.ts';
import './friends-panel.ts';
import './dm-view.ts';
import './group-form.ts';
import './user-avatar.ts';

/** Accueil connecté : trois colonnes, une seule sous 700 px. */
@customElement('home-page')
export class HomePage extends LitElement {
  static styles = [
    sharedStyles,
    css`
      .home { display: grid; grid-template-columns: 72px 240px 1fr; min-height: 100vh; }
      .rail { background: #111214; padding: var(--s3); display: flex; flex-direction: column; gap: var(--s2); align-items: center; }
      .rail i { width: 48px; height: 48px; border-radius: 16px; background: var(--surface); display: block; }
      .rail i:first-child { background: var(--accent); }
      .side { background: #202225; padding: var(--s4); display: flex; flex-direction: column; }
      .side img { height: 28px; width: auto; align-self: flex-start; margin-bottom: var(--s4); }
      .me { margin-top: auto; display: flex; align-items: center; gap: 10px; background: #18191c; border-radius: var(--r-md); padding: var(--s2); }
      .name { font-weight: 600; flex: 1; overflow: hidden; text-overflow: ellipsis; }
      .feed { display: flex; flex-direction: column; align-items: center; padding: var(--s5); color: var(--muted); overflow-y: auto; }
      .feed h2 { color: var(--text); margin: 0 0 6px; }
      .feed p, .hint { margin: 0; }
      .dm { background: none; border: 0; color: var(--text); text-align: left; cursor: pointer; font: inherit; padding: var(--s2); border-radius: var(--r-md); display: flex; flex-direction: column; }
      .dm:hover { background: var(--surface); }
      .dm small { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .out { font-size: 13px; }
      @media (max-width: 700px) { .home { grid-template-columns: 1fr; } .rail, .side { display: none; } }
    `,
  ];

  @property() username = '';
  @property() userId = '';
  @property({ attribute: false }) avatarFileId: string | null = null;
  @state() private dms: Conversation[] = [];
  @state() private convs: Conversation[] = [];
  @state() private groups: { space: Space; members: Member[] }[] = [];
  @state() private creating = false;
  @state() private open: { conversationId: string; peerName: string; spaceId?: string } | null = null;
  @state() private leaving = false;
  @state() private error = '';

  private stopLive?: () => void;
  private stopProbe?: () => void;
  private offFrames?: () => void;
  private loadSeq = 0;
  private groupSeq = 0;

  private start() {
    this.stopLive = startLive();
    this.stopProbe = startProbe(this.userId);
  }

  private stop() {
    this.stopLive?.();
    this.stopProbe?.();
    this.stopLive = this.stopProbe = undefined;
  }

  connectedCallback() {
    super.connectedCallback();
    this.start();
    this.offFrames = onFrame((f) => {
      if (f.type === 'presence.updated') {
        this.groups = applyPresence(this.groups, f.data.user_id as string, (f.data.status as Presence | null) ?? null);
        return;
      }
      const fx = homeFrameEffect(f.type, f.data, this.open?.spaceId);
      if (fx.close) this.open = null;
      if (fx.reload === 'all') void this.loadAll();
      else if (fx.reload === 'convs') void this.loadDms();
    });
    void this.loadAll();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.stop();
    this.offFrames?.();
  }

  /** Recharge entière ; la réponse d'une requête périmée est jetée. */
  private async loadDms() {
    const n = ++this.loadSeq;
    try {
      const r = await conversations();
      if (n === this.loadSeq) {
        this.convs = r.conversations;
        this.dms = dmConversations(r.conversations);
      }
    } catch {
      // la liste garde son dernier état
    }
  }

  /** Les groupes d'abord, puis les conversations (`client_rules`). */
  private async loadAll() {
    await this.loadGroups();
    await this.loadDms();
  }

  private async loadGroups() {
    const n = ++this.groupSeq;
    try {
      const r = await spaces();
      const list = await Promise.all(
        r.spaces
          .filter((sp) => sp.kind === 'group')
          .map(async (space) => ({
            space,
            members: await spaceMembers(space.space_id).then((m) => m.members).catch(() => [] as Member[]),
          })),
      );
      if (n === this.groupSeq) this.groups = list;
    } catch {
      // la liste garde son dernier état
    }
  }

  private async openGroup(space: Space) {
    await this.loadAll();
    this.creating = false;
    this.open = { conversationId: space.conversation_id, peerName: '', spaceId: space.space_id };
  }

  private groupInfo() {
    const o = this.open;
    const g = o?.spaceId ? this.groups.find((x) => x.space.space_id === o.spaceId) : undefined;
    if (!o || !g) return null;
    const markers = this.convs.find((c) => c.conversation_id === o.conversationId)?.read_markers ?? [];
    return { space: g.space, members: g.members, markers };
  }

  private async out() {
    this.stop();
    this.leaving = true;
    this.error = '';
    try {
      await logout();
      navigate('/login');
    } catch (e) {
      this.leaving = false;
      if (!this.stopLive) this.start();
      if (e instanceof NetworkError) this.error = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else if (e instanceof ApiError && e.code === 'unauthenticated') return; // le gestionnaire de session perdue a déjà navigué
      else this.error = 'Une erreur est survenue. Réessaie.';
    }
  }

  private renderOpen() {
    const o = this.open!;
    const group = this.groupInfo();
    const title = group ? groupTitle(group.space, group.members, this.userId) : o.peerName;
    return html`<dm-view .conversationId=${o.conversationId} .peerName=${title} .myId=${this.userId} .group=${group}
      @group-changed=${(e: CustomEvent<{ left: boolean }>) => { if (e.detail.left) this.open = null; void this.loadAll(); }}
      @close-dm=${() => { this.open = null; void this.loadDms(); }}></dm-view>`;
  }

  private settings(e: Event) {
    e.preventDefault();
    navigate('/settings');
  }

  render() {
    return html`<div class="home">
      <nav class="rail" aria-label="Serveurs"><i></i><i></i></nav>
      <aside class="side">
        <img src="/brand/racconnect-sur-fond-sombre.png" alt="Racconnect" height="28" />
        <strong>Messages</strong>
        ${this.dms.length === 0
          ? html`<p class="hint">Aucune conversation.</p>`
          : this.dms.map((c) => html`<button class="dm" @click=${() => { this.creating = false; this.open = { conversationId: c.conversation_id, peerName: c.peer?.username ?? 'Compte supprimé' }; }}>
              <span style="display:flex;align-items:center;gap:var(--s2)"><user-avatar .fileId=${c.peer?.avatar_file_id ?? null} .size=${28}></user-avatar>${c.peer?.username ?? 'Compte supprimé'}</span><small>${previewText(c.last_message)}</small></button>`)}
        <strong style="margin-top:var(--s4)">Groupes</strong>
        ${this.groups.length === 0
          ? html`<p class="hint">Aucun groupe.</p>`
          : this.groups.map((g) => html`<button class="dm" @click=${() => { this.creating = false; this.open = { conversationId: g.space.conversation_id, peerName: '', spaceId: g.space.space_id }; }}>
              <span>${groupTitle(g.space, g.members, this.userId)}</span><small>${previewText(this.convs.find((c) => c.conversation_id === g.space.conversation_id)?.last_message ?? null)}</small></button>`)}
        <button class="link" style="align-self:flex-start;margin-top:var(--s2)" @click=${() => { this.open = null; this.creating = true; }}>Nouveau groupe</button>
        <div class="me">
          <user-avatar .fileId=${this.avatarFileId} .size=${36}></user-avatar>
          <div class="name">${this.username}</div>
          <a class="link out" href="/settings" @click=${this.settings}>Mon compte</a>
          <button class="link out" ?disabled=${this.leaving} @click=${this.out}>
            ${this.leaving ? '…' : 'Déconnexion'}
          </button>
        </div>
        ${this.error ? html`<div class="alert err" role="alert" style="margin:8px 0 0">${this.error}</div>` : ''}
      </aside>
      <section class="feed">
        ${this.creating
          ? html`<group-form @open-group=${(e: CustomEvent<Space>) => void this.openGroup(e.detail)}
              @close-dm=${() => { this.creating = false; }}></group-form>`
          : this.open
          ? this.renderOpen()
          : html`<h2>Bienvenue, ${this.username}</h2>
        <friends-panel @open-dm=${(e: CustomEvent) => { this.open = e.detail; void this.loadDms(); }}></friends-panel>`}
      </section>
    </div>`;
  }
}
