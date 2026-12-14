import { LitElement, css, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, createGroup, friends, type Friend } from '../lib/api.ts';
import { NETWORK_TEXT } from '../lib/friends.ts';
import { DELETED_USER } from '../lib/dm.ts';
import { groupErrorText, pickState } from '../lib/group.ts';
import { sharedStyles } from '../styles/shared.ts';
import './text-field.ts';

/** Création d'un groupe : nom facultatif, 1 à 9 amis. */
@customElement('group-form')
export class GroupForm extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); max-width: 560px; width: 100%; display: block; }
      h2 { font-size: 18px; margin: 0 0 var(--s3); }
      ul { list-style: none; margin: var(--s3) 0; padding: 0; display: flex; flex-direction: column; gap: var(--s2); }
      li { background: var(--surface); border-radius: var(--r-md); padding: var(--s2) var(--s3); }
      li label { display: flex; align-items: center; gap: var(--s3); cursor: pointer; }
      .row { display: flex; gap: var(--s3); align-items: center; }
      .row .btn { width: auto; margin: 0; padding: 0 var(--s5); }
    `,
  ];

  @state() private list: Friend[] = [];
  @state() private picked = new Set<string>();
  @state() private name = '';
  @state() private loading = true;
  @state() private error = '';
  @state() private sending = false;

  connectedCallback() {
    super.connectedCallback();
    void this.load();
  }

  private async load() {
    this.loading = true;
    try {
      this.list = (await friends()).friends;
      this.error = '';
    } catch (e) {
      this.error = e instanceof ApiError || e instanceof Error ? groupErrorText(e) : NETWORK_TEXT;
    } finally {
      this.loading = false;
    }
  }

  private toggle(id: string, on: boolean) {
    const s = new Set(this.picked);
    if (on) s.add(id);
    else s.delete(id);
    this.picked = s;
  }

  private cancel() {
    this.dispatchEvent(new CustomEvent('close-dm', { bubbles: true, composed: true }));
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.sending || !pickState(this.picked.size).canSubmit) return;
    this.sending = true;
    this.error = '';
    try {
      const space = await createGroup([...this.picked], this.name.trim() || null);
      this.dispatchEvent(new CustomEvent('open-group', { detail: space, bubbles: true, composed: true }));
    } catch (err) {
      this.sending = false;
      if (!(err instanceof ApiError && err.status === 401)) this.error = groupErrorText(err);
    }
  }

  render() {
    const { full, canSubmit } = pickState(this.picked.size);
    return html`
      <h2>Nouveau groupe</h2>
      <form @submit=${this.submit}>
        <text-field name="group-name" label="Nom du groupe (facultatif)" .value=${this.name}
          hint="100 caractères au plus. Sans nom, le groupe porte les noms des membres."
          @field-input=${(e: Event) => { this.name = (e.target as HTMLElement & { value: string }).value; }}></text-field>
        <h2 style="margin-top:var(--s4)">Amis à ajouter (1 à 9)</h2>
        ${this.loading ? html`<p role="status"><span class="spin big"></span> Chargement…</p>` : nothing}
        ${!this.loading && this.list.length === 0 && !this.error ? html`<p class="hint">Tu n'as pas encore d'ami à ajouter.</p>` : nothing}
        <ul>
          ${this.list.map((f) => {
            const on = this.picked.has(f.user_id);
            return html`<li><label>
              <input type="checkbox" .checked=${on} ?disabled=${!on && full}
                @change=${(e: Event) => this.toggle(f.user_id, (e.target as HTMLInputElement).checked)} />
              <span>${f.username ?? DELETED_USER}</span></label></li>`;
          })}
        </ul>
        <p class="hint" role="status">${this.picked.size} sélectionné(s) sur 9${full ? ' : maximum atteint.' : '.'}</p>
        ${this.error ? html`<div class="alert err" role="alert">${this.error}</div>` : nothing}
        <div class="row">
          <button class="btn" ?disabled=${this.sending || !canSubmit}>${this.sending ? 'Création…' : 'Créer le groupe'}</button>
          <button type="button" class="btn ghost" style="margin:0;width:auto;padding:0 var(--s5)" @click=${this.cancel}>Annuler</button>
        </div>
      </form>
    `;
  }
}
