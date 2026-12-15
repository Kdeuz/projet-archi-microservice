import { LitElement, css, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { live } from 'lit/directives/live.js';
import {
  ApiError, NetworkError, conversations, logout, serverChannels, setPresence, spaceImageUrl, spaceMembers, spaces,
  type ChannelRead, type Conversation, type Member, type Presence, type ServerLayout, type Space,
} from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import { onFrame, startLive } from '../lib/live.ts';
import { DELETED_USER, dmConversations, previewText } from '../lib/dm.ts';
import { applyPresence, groupTitle, homeFrameEffect } from '../lib/group.ts';
import { PRESENCES, presenceColor, presenceErrorText, selfPresence } from '../lib/presence.ts';
import { presenceLabel } from '../lib/friends.ts';
import { startProbe } from '../lib/probe.ts';
import { applyChannelFrame, channelGroups, frameSpaceId, initial } from '../lib/server.ts';
import './friends-panel.ts';
import './dm-view.ts';
import './group-form.ts';
import './server-form.ts';
import './invite-form.ts';
import './user-avatar.ts';
import './brand-logo.ts';
import { applyTheme, currentTheme } from '../lib/theme.ts';

const NO_MARKERS: never[] = [];

/** Accueil connecté : trois colonnes, une seule sous 700 px. */
@customElement('home-page')
export class HomePage extends LitElement {
  static styles = [
    sharedStyles,
    css`
      .home { display: grid; grid-template-columns: 72px 240px 1fr; min-height: 100vh; }
      .rail { background: var(--rail); padding: var(--s3); display: flex; flex-direction: column; gap: var(--s2); align-items: center; }
      .rail button { width: 48px; height: 48px; border-radius: 16px; border: 0; padding: 0; background: var(--surface); color: var(--text); font: inherit; font-size: 20px; font-weight: 700; cursor: pointer; display: grid; place-items: center; overflow: hidden; flex: none; }
      .rail button.home-btn { background: var(--accent); color: var(--on-accent); }
      .rail button[aria-current='true'] { box-shadow: 0 0 0 2px var(--accent); }
      .rail button img { width: 100%; height: 100%; object-fit: cover; display: block; }
      .chan { background: none; border: 0; color: var(--muted); text-align: left; cursor: pointer; font: inherit; padding: var(--s2); border-radius: var(--r-md); }
      .chan:hover, .chan[aria-current='true'] { background: var(--surface); }
      .chan.unread { color: var(--text); font-weight: 700; }
      .cat { font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); margin-top: var(--s3); }
      .side { background: var(--side); padding: var(--s4); display: flex; flex-direction: column; }
      .side brand-logo { align-self: flex-start; margin-bottom: var(--s4); }
      .me { margin-top: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 10px; background: var(--deep); border-radius: var(--r-md); padding: var(--s2); }
      .acts { flex-basis: 100%; display: flex; flex-wrap: wrap; justify-content: space-between; gap: var(--s1) var(--s3); }
      .av { position: relative; flex: none; width: 36px; height: 36px; line-height: 0; }
      .sdot { position: absolute; right: -2px; bottom: -2px; width: 12px; height: 12px; border-radius: 9999px; border: 2px solid var(--deep); box-sizing: border-box; }
      .who { flex: 1; min-width: 0; }
      .name, .eff { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .name { font-weight: 600; }
      .eff { color: var(--muted); font-size: 12px; }
      .pick { margin-top: var(--s2); display: flex; align-items: center; justify-content: space-between; gap: var(--s2); font-size: 13px; color: var(--muted); }
      .pick select { background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-md); padding: var(--s2); font: inherit; min-width: 0; }
      .feed { display: flex; flex-direction: column; align-items: center; padding: var(--s5); color: var(--muted); overflow-y: auto; }
      .feed h2 { color: var(--text); margin: 0 0 6px; }
      .feed p, .hint { margin: 0; }
      .dm { background: none; border: 0; color: var(--text); text-align: left; cursor: pointer; font: inherit; padding: var(--s2); border-radius: var(--r-md); display: flex; flex-direction: column; }
      .dm:hover { background: var(--surface); }
      .dm small { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .out { font-size: 13px; }
      .nav { display: contents; }
      .menu-btn, .close-btn, .veil { display: none; }
      @media (max-width: 700px) {
        .home { grid-template-columns: 1fr; }
        .menu-btn { display: block; margin: var(--s2) var(--s3); padding: var(--s2) var(--s3); background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-md); font: inherit; cursor: pointer; }
        .nav { display: none; }
        .nav.open { display: flex; position: fixed; inset: 0 auto 0 0; z-index: 20; max-width: 100vw; }
        .nav.open .rail { overflow-y: auto; }
        .nav.open .side { width: 240px; overflow-y: auto; background: var(--side); }
        .nav.open .veil { display: block; position: fixed; inset: 0; z-index: -1; background: var(--overlay); border: 0; padding: 0; cursor: default; }
        .nav.open .close-btn { display: block; align-self: flex-end; margin-bottom: var(--s2); padding: var(--s1) var(--s3); background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-md); font: inherit; cursor: pointer; }
      }
    `,
  ];

  @property() username = '';
  @property() userId = '';
  @property({ attribute: false }) avatarFileId: string | null = null;
  @state() private dms: Conversation[] = [];
  @state() private convs: Conversation[] = [];
  @state() private groups: { space: Space; members: Member[] }[] = [];
  @property({ attribute: false }) openServerId: string | undefined;
  @state() private servers: Space[] = [];
  @state() private selected: Space | null = null;
  @state() private server: { layout: ServerLayout; reads: ChannelRead[]; members: Member[] } | null = null;
  @state() private serverError = '';
  @state() private serverLoading = false;
  @state() private creating = false;
  @state() private creatingServer = false;
  @state() private inviting = false;
  @state() private open: { conversationId: string; peerName: string; spaceId?: string; channel?: boolean } | null = null;
  @state() private leaving = false;
  @state() private error = '';
  @state() private self: { chosen: Presence; effective: Presence } | null = null;
  @state() private picking = false;
  @state() private drawer = false;
  private onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && this.drawer) this.drawer = false; };
  private onTheme = () => this.requestUpdate();

  private stopLive?: () => void;
  private stopProbe?: () => void;
  private offFrames?: () => void;
  private loadSeq = 0;
  private groupSeq = 0;
  private serverSeq = 0;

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
    window.addEventListener('keydown', this.onKey);
    window.addEventListener('theme-change', this.onTheme);
    this.start();
    this.offFrames = onFrame((f) => {
      const sp = selfPresence(f);
      if (sp) this.self = sp;
      if (f.type === 'presence.updated') {
        this.groups = applyPresence(this.groups, f.data.user_id as string, (f.data.status as Presence | null) ?? null);
        return;
      }
      const sel = this.selected;
      if (sel) {
        if (f.type === 'space.removed' && f.data.space_id === sel.space_id) {
          this.serverSeq++;
          this.selected = null;
          this.server = null;
          this.serverError = '';
          this.inviting = false;
          this.open = null;
        } else if ((f.type === 'space.updated' || f.type === 'member.updated') && frameSpaceId(f.data) === sel.space_id && this.server) {
          void this.loadServer(sel, false);
        } else if ((f.type === 'message.created' || f.type === 'read_marker.updated') && this.server) {
          const reads = applyChannelFrame(this.server.reads, f);
          if (reads !== this.server.reads) this.server = { ...this.server, reads };
        }
      }
      const fx = homeFrameEffect(f.type, f.data, this.open?.spaceId);
      if (fx.close) this.open = null;
      if (fx.reload === 'all') void this.loadAll();
      else if (fx.reload === 'convs' && !this.server?.reads.some((r) => r.conversation_id === f.data.conversation_id)) void this.loadDms();
    });
    void this.loadAll().then(() => {
      const id = this.openServerId;
      const space = id ? this.servers.find((x) => x.space_id === id) : undefined;
      if (space) void this.loadServer(space, true);
      if (id) history.replaceState(null, '', location.href);
    });
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    window.removeEventListener('keydown', this.onKey);
    window.removeEventListener('theme-change', this.onTheme);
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
      const all = r.spaces;
      const list = await Promise.all(
        all
          .filter((sp) => sp.kind === 'group')
          .map(async (space) => ({
            space,
            members: await spaceMembers(space.space_id).then((m) => m.members).catch(() => [] as Member[]),
          })),
      );
      if (n === this.groupSeq) {
        this.groups = list;
        this.servers = all.filter((sp) => sp.kind === 'server');
        const cur = this.selected;
        const fresh = cur ? this.servers.find((x) => x.space_id === cur.space_id) : undefined;
        if (fresh) this.selected = fresh;
      }
    } catch {
      // la liste garde son dernier état
    }
  }

  private async openGroup(space: Space) {
    await this.loadAll();
    this.creating = false;
    this.open = { conversationId: space.conversation_id!, peerName: '', spaceId: space.space_id };
  }

  /** Charge salons et membres ; `first` : le serveur s'ouvre et son premier salon aussi. */
  private async loadServer(space: Space, first: boolean) {
    const n = ++this.serverSeq;
    if (first) {
      this.selected = space;
      this.server = null;
      this.open = null;
      this.creating = this.creatingServer = this.inviting = false;
    }
    this.serverError = '';
    this.serverLoading = first;
    try {
      const [c, m] = await Promise.all([serverChannels(space.space_id), spaceMembers(space.space_id)]);
      if (n !== this.serverSeq) return;
      this.server = { layout: c.layout, reads: c.channels, members: m.members };
      if (first) this.openFirst();
    } catch (e) {
      if (n !== this.serverSeq) return;
      if (first && !(e instanceof ApiError && e.status === 401)) this.serverError = 'Impossible de charger les salons.';
    } finally {
      if (n === this.serverSeq) this.serverLoading = false;
    }
  }

  private openFirst() {
    const first = this.server ? channelGroups(this.server.layout)[0]?.channels[0] : undefined;
    if (first) this.openChannel(first.conversation_id, first.name);
  }

  private openChannel(conversationId: string, name: string) {
    this.creating = this.creatingServer = this.inviting = false;
    this.open = { conversationId, peerName: '# ' + name, spaceId: this.selected?.space_id, channel: true };
  }

  /** Retour à l'accueil : plus de serveur ouvert. */
  private goHome() {
    this.serverSeq++;
    this.selected = null;
    this.server = null;
    this.serverError = '';
    this.creating = this.creatingServer = this.inviting = false;
    this.open = null;
  }

  private async serverCreated(space: Space) {
    await this.loadAll();
    await this.loadServer(space, true);
  }

  private groupInfo() {
    const o = this.open;
    const g = o?.spaceId ? this.groups.find((x) => x.space.space_id === o.spaceId) : undefined;
    if (!o || !g) return null;
    return { space: g.space, members: g.members };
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

  private renderHomeSide() {
    return html`
        <strong>Messages</strong>
        ${this.dms.length === 0
          ? html`<p class="hint">Aucune conversation.</p>`
          : this.dms.map((c) => html`<button class="dm" @click=${() => { this.creating = this.creatingServer = false; this.open = { conversationId: c.conversation_id, peerName: c.peer?.username ?? DELETED_USER }; }}>
              <span style="display:flex;align-items:center;gap:var(--s2)"><user-avatar .fileId=${c.peer?.avatar_file_id ?? null} .size=${28}></user-avatar>${c.peer?.username ?? DELETED_USER}</span><small>${previewText(c.last_message)}</small></button>`)}
        <strong style="margin-top:var(--s4)">Groupes</strong>
        ${this.groups.length === 0
          ? html`<p class="hint">Aucun groupe.</p>`
          : this.groups.map((g) => html`<button class="dm" @click=${() => { this.creating = this.creatingServer = false; this.open = { conversationId: g.space.conversation_id!, peerName: '', spaceId: g.space.space_id }; }}>
              <span>${groupTitle(g.space, g.members, this.userId)}</span><small>${previewText(this.convs.find((c) => c.conversation_id === g.space.conversation_id)?.last_message ?? null)}</small></button>`)}
        <button class="link" style="align-self:flex-start;margin-top:var(--s2)" @click=${() => { this.open = null; this.creatingServer = false; this.creating = true; }}>Nouveau groupe</button>
    `;
  }

  private renderServerSide() {
    const sv = this.selected!;
    const data = this.server;
    return html`
      <strong style="overflow-wrap:anywhere">${sv.name}</strong>
      <button class="link" style="align-self:flex-start;margin:var(--s2) 0" @click=${() => { this.open = null; this.creating = this.creatingServer = false; this.inviting = true; }}>Inviter</button>
      ${this.serverLoading ? html`<p class="hint" role="status"><span class="spin"></span> Chargement…</p>` : nothing}
      ${this.serverError
        ? html`<div class="alert err" role="alert">${this.serverError}
            <button class="link" @click=${() => void this.loadServer(sv, true)}>Réessayer</button></div>`
        : nothing}
      ${data && data.layout.channels.length === 0 ? html`<p class="hint">Aucun salon.</p>` : nothing}
      ${data ? channelGroups(data.layout).map((g) => html`
        ${g.category ? html`<div class="cat">${g.category.name}</div>` : nothing}
        ${g.channels.map((c) => {
          const r = data.reads.find((x) => x.conversation_id === c.conversation_id);
          const unread = !!r && r.seq > r.last_read_seq;
          return html`<button class="chan ${unread ? 'unread' : ''}" aria-current=${this.open?.conversationId === c.conversation_id ? 'true' : nothing}
            @click=${() => this.openChannel(c.conversation_id, c.name)}># ${c.name}</button>`;
        })}`) : nothing}
    `;
  }

  private renderOpen() {
    const o = this.open!;
    if (o.channel && this.selected && this.server) {
      return html`<dm-view channel .conversationId=${o.conversationId} .peerName=${o.peerName} .myId=${this.userId}
        .group=${{ space: this.selected, members: this.server.members }} .markers=${NO_MARKERS}
        @close-dm=${() => { this.open = null; }}></dm-view>`;
    }
    const group = this.groupInfo();
    const title = group ? groupTitle(group.space, group.members, this.userId) : o.peerName;
    return html`<dm-view .conversationId=${o.conversationId} .peerName=${title} .myId=${this.userId} .group=${group} .markers=${this.convs.find((c) => c.conversation_id === o.conversationId)?.read_markers ?? []}
      @group-changed=${(e: CustomEvent<{ left: boolean }>) => { if (e.detail.left) this.open = null; void this.loadAll(); }}
      @close-dm=${() => { this.open = null; void this.loadDms(); }}></dm-view>`;
  }

  private async choose(e: Event) {
    const sel = e.target as HTMLSelectElement;
    const status = sel.value as Presence;
    if (this.picking || !PRESENCES.includes(status)) return;
    this.picking = true;
    this.error = '';
    try {
      await setPresence(status);
      this.self = { chosen: status, effective: status };
    } catch (err) {
      const t = presenceErrorText(err);
      this.error = t ?? '';
      this.requestUpdate(); // `live` remet le <select> sur l'état précédent
    } finally {
      this.picking = false;
    }
  }

  private settings(e: Event) {
    e.preventDefault();
    navigate('/settings');
  }

  private navClick(e: Event) {
    const t = e.target as HTMLElement;
    if (t.closest('button, a') && !t.closest('select')) this.drawer = false;
  }

  private toggleTheme() {
    applyTheme(currentTheme() === 'light' ? 'dark' : 'light');
  }

  render() {
    const light = currentTheme() === 'light';
    return html`<div class="home">
      <div id="nav" class="nav ${this.drawer ? 'open' : ''}" @click=${this.navClick}>
      <button class="veil" aria-label="Fermer le menu" tabindex="-1" @click=${() => (this.drawer = false)}></button>
      <nav class="rail" aria-label="Serveurs">
        <button class="home-btn" aria-label="Messages privés" aria-current=${this.selected ? nothing : 'true'} @click=${() => this.goHome()}>✉</button>
        ${this.servers.map((sv) => html`<button aria-label=${sv.name ?? ''} title=${sv.name ?? ''} aria-current=${this.selected?.space_id === sv.space_id ? 'true' : nothing}
          @click=${() => void this.loadServer(sv, true)}>${sv.icon_file_id ? html`<img src=${spaceImageUrl(sv.icon_file_id)} alt="" />` : initial(sv.name)}</button>`)}
        <button aria-label="Créer un serveur" @click=${() => { this.open = null; this.creating = this.inviting = false; this.creatingServer = true; }}>+</button>
      </nav>
      <aside class="side">
        <button class="close-btn" @click=${() => (this.drawer = false)}>Fermer</button>
        <brand-logo .height=${28}></brand-logo>
        ${this.selected ? this.renderServerSide() : this.renderHomeSide()}
        <div class="me">
          <div class="av" aria-hidden="true"><user-avatar .fileId=${this.avatarFileId} .size=${36}></user-avatar><span class="sdot" style="background:${presenceColor(this.self?.effective ?? null)}"></span></div>
          <div class="who"><div class="name">${this.username}</div><div class="eff" role="status">${this.self ? presenceLabel(this.self.effective) : ''}</div></div>
          <div class="acts">
            <a class="link out" href="/settings" @click=${this.settings}>Mon compte</a>
            <button class="link out" aria-label=${light ? 'Passer au thème sombre' : 'Passer au thème clair'} @click=${this.toggleTheme}>${light ? 'Sombre' : 'Clair'}</button>
            <button class="link out" ?disabled=${this.leaving} @click=${this.out}>
              ${this.leaving ? '…' : 'Déconnexion'}
            </button>
          </div>
        </div>
        <label class="pick">Mon état
          <select aria-label="Choisir mon état" ?disabled=${!this.self || this.picking} @change=${this.choose}>
            ${PRESENCES.map((p) => html`<option value=${p} .selected=${live(p === this.self?.chosen)}>${presenceLabel(p)}</option>`)}
          </select>
        </label>
        ${this.error ? html`<div class="alert err" role="alert" style="margin:8px 0 0">${this.error}</div>` : ''}
      </aside>
      </div>
      <section class="feed">
        <button class="menu-btn" aria-expanded=${this.drawer ? 'true' : 'false'} aria-controls="nav" @click=${() => (this.drawer = true)}>Menu</button>
        ${this.creatingServer
          ? html`<server-form @open-server=${(e: CustomEvent<Space>) => void this.serverCreated(e.detail)}
              @close-dm=${() => { this.creatingServer = false; }}></server-form>`
          : this.inviting && this.selected
          ? html`<invite-form .spaceId=${this.selected.space_id} @close-dm=${() => { this.inviting = false; this.openFirst(); }}></invite-form>`
          : this.creating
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
