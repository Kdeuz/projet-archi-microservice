import { LitElement, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { deleteAccount } from '../lib/api.ts';
import { deleteErrorText } from '../lib/exports.ts';
import { navigate } from '../lib/router.ts';
import { sharedStyles } from '../styles/shared.ts';
import type { TextField } from './text-field.ts';
import './text-field.ts';

/** Section « Supprimer mon compte » : mot de passe, puis retour à `/login`. */
@customElement('delete-account')
export class DeleteAccount extends LitElement {
  static styles = [sharedStyles];

  @state() private password = '';
  @state() private fieldError = '';
  @state() private alert = '';
  @state() private busy = false;

  private focusField() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field')?.focus());
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.fieldError = '';
    this.alert = '';
    if (!this.password) {
      this.fieldError = 'Saisis ton mot de passe.';
      this.focusField();
      return;
    }
    this.busy = true;
    try {
      await deleteAccount(this.password);
      navigate('/login?deleted=1');
    } catch (err) {
      const r = deleteErrorText(err);
      if (r?.field) {
        this.fieldError = r.text;
        this.focusField();
      } else if (r) {
        this.alert = r.text;
        this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
      }
    } finally {
      this.busy = false;
    }
  }

  render() {
    return html`<section>
      <h2>Supprimer mon compte</h2>
      <p class="sub">La suppression est définitive.</p>
      ${this.alert ? html`<div class="alert err" role="alert" tabindex="-1">${this.alert}</div>` : nothing}
      <form novalidate @submit=${this.submit}>
        <text-field
          name="delete-password" label="Mot de passe" type="password" autocomplete="current-password"
          .value=${this.password} .error=${this.fieldError}
          @field-input=${(e: Event) => (this.password = (e.target as TextField).value)}
        ></text-field>
        <button class="btn danger" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Suppression…` : 'Supprimer mon compte'}
        </button>
      </form>
    </section>`;
  }
}
