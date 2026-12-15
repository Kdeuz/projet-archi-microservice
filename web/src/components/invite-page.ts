import { LitElement, css, html, nothing, type PropertyValues } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, acceptInvite, invitePreview, spaceImageUrl, type InvitePreview } from '../lib/api.ts';
import { navigate } from '../lib/router.ts';
import { initial, inviteCode, serverErrorText } from '../lib/server.ts';
import { sharedStyles } from '../styles/shared.ts';
import './auth-card.ts';

type Dead = 'expired' | 'unknown';

/** Aperçu d'un lien d'invitation et entrée dans le serveur. */
@customElement('invite-page')
export class InvitePage extends LitElement {
  static styles = [
    sharedStyles,
    css`
      .card { text-align: center; }
      .pic { width: 72px; height: 72px; border-radius: 16px; margin: 0 auto var(--s3); background: var(--accent); color: var(--on-accent); display: grid; place-items: center; font-size: 32px; font-weight: 700; overflow: hidden; }
      .pic img { width: 100%; height: 100%; object-fit: cover; }
      h1 { overflow-wrap: anywhere; }
    `,
  ];

  @property() code = '';
  @state() private preview: InvitePreview | null = null;
  @state() private dead: Dead | null = null;
  @state() private loading = true;
  @state() private error = '';
  @state() private sending = false;
  private seq = 0;

  protected willUpdate(changed: PropertyValues) {
    if (changed.has('code')) void this.load();
  }

  private async load() {
    const n = ++this.seq;
    this.preview = null;
    this.dead = null;
    this.error = '';
    this.sending = false;
    if (!inviteCode('/invite/' + this.code)) {
      this.dead = 'unknown';
      this.loading = false;
      return;
    }
    this.loading = true;
    try {
      const p = await invitePreview(this.code);
      if (n === this.seq) this.preview = p;
    } catch (e) {
      if (n !== this.seq) return;
      this.fail(e);
    } finally {
      if (n === this.seq) this.loading = false;
    }
  }

  /** `410` : lien inactif ; `404` : lien inconnu ; le reste reste une erreur à réessayer. */
  private fail(e: unknown) {
    if (e instanceof ApiError && e.status === 401) return;
    if (e instanceof ApiError && (e.code === 'invite_expired' || e.status === 410)) this.dead = 'expired';
    else if (e instanceof ApiError && e.status === 404) this.dead = 'unknown';
    else this.error = serverErrorText(e);
  }

  private async join() {
    const p = this.preview;
    if (!p || this.sending) return;
    if (p.is_member) return navigate('/', { server: p.space.space_id });
    this.sending = true;
    this.error = '';
    try {
      const space = await acceptInvite(this.code);
      navigate('/', { server: space.space_id });
    } catch (e) {
      this.sending = false;
      this.fail(e);
    }
  }

  private home = () => navigate('/');

  render() {
    const p = this.preview;
    return html`<auth-card centered><div class="card">
      ${this.loading ? html`<p role="status"><span class="spin big"></span> Chargement…</p>` : nothing}
      ${this.dead
        ? html`<div class="alert err" role="alert">${this.dead === 'expired'
              ? "Ce lien a expiré ou n'est plus valide."
              : "Ce lien d'invitation n'existe pas."}</div>
          <button class="btn" @click=${this.home}>Retour à l'accueil</button>`
        : nothing}
      ${p && !this.dead
        ? html`<div class="pic">${p.space.icon_file_id ? html`<img src=${spaceImageUrl(p.space.icon_file_id)} alt="" />` : initial(p.space.name)}</div>
          <h1>${p.space.name}</h1>
          <p class="sub">${p.space.member_count} membre${p.space.member_count > 1 ? 's' : ''}</p>
          ${this.error ? html`<div class="alert err" role="alert">${this.error}</div>` : nothing}
          <button class="btn" ?disabled=${this.sending} @click=${this.join}>
            ${this.sending ? html`<span class="spin"></span>` : nothing}${p.is_member ? 'Ouvrir le serveur' : 'Rejoindre le serveur'}</button>`
        : nothing}
      ${!p && !this.dead && !this.loading && this.error
        ? html`<div class="alert err" role="alert">${this.error}</div>
          <button class="btn ghost" @click=${() => void this.load()}>Réessayer</button>`
        : nothing}
    </div></auth-card>`;
  }
}
