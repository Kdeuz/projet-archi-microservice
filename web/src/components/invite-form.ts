import { LitElement, css, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, createInvite } from '../lib/api.ts';
import { INVITE_AGES, INVITE_AGE_DEFAULT, INVITE_USES, INVITE_USES_DEFAULT, inviteErrorText, inviteUrl } from '../lib/server.ts';
import { sharedStyles } from '../styles/shared.ts';

const val = (v: number | null) => (v === null ? 'null' : String(v));
const parse = (s: string) => (s === 'null' ? null : Number(s));

/** Création d'un lien d'invitation : durée, utilisations, champ du lien et copie. */
@customElement('invite-form')
export class InviteForm extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); max-width: 560px; width: 100%; display: block; }
      h2 { font-size: 18px; margin: 0 0 var(--s3); }
      label { display: block; font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); margin: var(--s4) 0 6px; }
      select, input { width: 100%; height: 44px; background: var(--field); border: 1px solid var(--border); border-radius: var(--r-md); color: var(--text); padding: 0 var(--s3); font: inherit; }
      .row { display: flex; gap: var(--s3); align-items: center; margin-top: var(--s4); }
      .row .btn { width: auto; margin: 0; padding: 0 var(--s5); }
    `,
  ];

  @property() spaceId = '';
  @state() private age: number | null = INVITE_AGE_DEFAULT;
  @state() private uses: number | null = INVITE_USES_DEFAULT;
  @state() private link = '';
  @state() private notice = '';
  @state() private error = '';
  @state() private sending = false;

  private cancel() {
    this.dispatchEvent(new CustomEvent('close-dm', { bubbles: true, composed: true }));
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.sending) return;
    this.sending = true;
    this.error = '';
    this.notice = '';
    try {
      const inv = await createInvite(this.spaceId, this.age, this.uses);
      this.link = inviteUrl(location.origin, inv.code);
    } catch (err) {
      if (!(err instanceof ApiError && err.status === 401)) this.error = inviteErrorText(err);
    } finally {
      this.sending = false;
    }
  }

  private async copy() {
    try {
      await navigator.clipboard.writeText(this.link);
      this.notice = 'Lien copié.';
    } catch {
      // Presse-papiers refusé : le champ reste sélectionnable à la main.
      (this.renderRoot.querySelector('input') as HTMLInputElement | null)?.select();
    }
  }

  render() {
    return html`
      <h2>Inviter des personnes</h2>
      <form @submit=${this.submit}>
        <label for="age">Expire après</label>
        <select id="age" @change=${(e: Event) => { this.age = parse((e.target as HTMLSelectElement).value); }}>
          ${INVITE_AGES.map((a) => html`<option value=${val(a.value)} ?selected=${a.value === this.age}>${a.label}</option>`)}
        </select>
        <label for="uses">Nombre d'utilisations</label>
        <select id="uses" @change=${(e: Event) => { this.uses = parse((e.target as HTMLSelectElement).value); }}>
          ${INVITE_USES.map((a) => html`<option value=${val(a.value)} ?selected=${a.value === this.uses}>${a.label}</option>`)}
        </select>
        ${this.error ? html`<div class="alert err" role="alert" style="margin-top:var(--s3)">${this.error}</div>` : nothing}
        <div class="row">
          <button class="btn" ?disabled=${this.sending}>${this.sending ? 'Création…' : 'Créer le lien'}</button>
          <button type="button" class="btn ghost" style="margin:0;width:auto;padding:0 var(--s5)" @click=${this.cancel}>Fermer</button>
        </div>
      </form>
      ${this.link
        ? html`<label for="link">Lien d'invitation</label>
          <input id="link" readonly .value=${this.link} @focus=${(e: Event) => (e.target as HTMLInputElement).select()} />
          <div class="row"><button type="button" class="btn ghost" style="margin:0;width:auto;padding:0 var(--s5)" @click=${this.copy}>Copier le lien</button></div>
          <div class="hint" role="status">${this.notice}</div>`
        : nothing}
    `;
  }
}
