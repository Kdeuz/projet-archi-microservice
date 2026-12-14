import { LitElement, css, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, createServer } from '../lib/api.ts';
import { serverErrorText } from '../lib/server.ts';
import { sharedStyles } from '../styles/shared.ts';
import './text-field.ts';

/** Création d'un serveur : un nom de 1 à 100 caractères. */
@customElement('server-form')
export class ServerForm extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { text-align: left; color: var(--text); max-width: 560px; width: 100%; display: block; }
      h2 { font-size: 18px; margin: 0 0 var(--s3); }
      .row { display: flex; gap: var(--s3); align-items: center; margin-top: var(--s4); }
      .row .btn { width: auto; margin: 0; padding: 0 var(--s5); }
    `,
  ];

  @state() private name = '';
  @state() private error = '';
  @state() private sending = false;

  private cancel() {
    this.dispatchEvent(new CustomEvent('close-dm', { bubbles: true, composed: true }));
  }

  private async submit(e: Event) {
    e.preventDefault();
    const name = this.name.trim();
    if (this.sending || !name) return;
    this.sending = true;
    this.error = '';
    try {
      const space = await createServer(name);
      // `sending` reste vrai : le parent ferme le formulaire.
      this.dispatchEvent(new CustomEvent('open-server', { detail: space, bubbles: true, composed: true }));
    } catch (err) {
      this.sending = false;
      if (!(err instanceof ApiError && err.status === 401)) this.error = serverErrorText(err);
    }
  }

  render() {
    return html`
      <h2>Nouveau serveur</h2>
      <form @submit=${this.submit}>
        <text-field name="server-name" label="Nom du serveur" .value=${this.name}
          hint="1 à 100 caractères."
          @field-input=${(e: Event) => { this.name = (e.target as HTMLElement & { value: string }).value; }}></text-field>
        ${this.error ? html`<div class="alert err" role="alert" style="margin-top:var(--s3)">${this.error}</div>` : nothing}
        <div class="row">
          <button class="btn" ?disabled=${this.sending || !this.name.trim()}>${this.sending ? 'Création…' : 'Créer le serveur'}</button>
          <button type="button" class="btn ghost" style="margin:0;width:auto;padding:0 var(--s5)" @click=${this.cancel}>Annuler</button>
        </div>
      </form>
    `;
  }
}
