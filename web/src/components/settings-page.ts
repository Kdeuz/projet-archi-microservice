import { LitElement, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, NetworkError, requestEmailChange, requestPasswordChange } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';
import './rate-limit.ts';

/** « Mon compte » : e-mail et mot de passe. */
@customElement('settings-page')
export class SettingsPage extends LitElement {
  static styles = [sharedStyles];

  @property() email = '';
  @state() private newEmail = '';
  @state() private error = '';
  @state() private top = '';
  @state() private busy = false;
  @state() private pwBusy = false;
  @state() private emailSent = '';
  @state() private pwSent = false;
  @state() private wait = 0;

  private focusMessage() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
  }

  private fail(err: unknown, field: boolean) {
    if (err instanceof NetworkError) this.top = 'Connexion impossible. Vérifie ton réseau et réessaie.';
    else if (err instanceof ApiError) {
      if (err.code === 'unauthenticated') return; // le gestionnaire de session perdue a déjà navigué
      if (err.code === 'rate_limited') {
        this.wait = err.retryAfter ?? 60;
        return;
      }
      if (field && err.code === 'email_taken') this.error = 'Cette adresse est déjà utilisée.';
      else if (field && err.status === 422) this.error = 'Cette adresse e-mail n’est pas valable.';
      else this.top = 'Une erreur est survenue. Réessaie.';
    } else throw err;
    if (this.top) this.focusMessage();
    else this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field')?.focus());
  }

  private async submitEmail(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.error = '';
    this.top = '';
    this.emailSent = '';
    const value = this.newEmail.trim();
    if (!value) {
      this.error = 'Saisis ta nouvelle adresse.';
      this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field')?.focus());
      return;
    }
    this.busy = true;
    try {
      await requestEmailChange(value);
      this.emailSent = value;
      this.newEmail = '';
    } catch (err) {
      this.fail(err, true);
    } finally {
      this.busy = false;
    }
  }

  private async changePassword() {
    if (this.pwBusy) return;
    this.top = '';
    this.pwSent = false;
    this.pwBusy = true;
    try {
      await requestPasswordChange();
      this.pwSent = true;
    } catch (err) {
      this.fail(err, false);
    } finally {
      this.pwBusy = false;
    }
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    if (this.wait > 0) {
      return html`<rate-limit .seconds=${this.wait} @done=${() => (this.wait = 0)}></rate-limit>`;
    }
    return html`<auth-card>
      <h1>Mon compte</h1>
      <p class="sub">Adresse actuelle : <strong>${this.email}</strong></p>
      ${this.top ? html`<div class="alert err" role="alert" tabindex="-1">${this.top}</div>` : nothing}
      <form novalidate @submit=${this.submitEmail}>
        <text-field
          name="new-email" label="Nouvelle adresse e-mail" type="email" autocomplete="email"
          .value=${this.newEmail} .error=${this.error}
          @field-input=${(e: Event) => (this.newEmail = (e.target as TextField).value)}
        ></text-field>
        ${this.emailSent
          ? html`<div class="alert ok" role="status">
              Un lien de confirmation vient d'être envoyé à ${this.emailSent}.
            </div>`
          : nothing}
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Envoi…` : 'Changer mon adresse'}
        </button>
      </form>
      ${this.pwSent
        ? html`<div class="alert ok" role="status">Un lien vient d'être envoyé à ton adresse e-mail.</div>`
        : nothing}
      <button type="button" class="btn ghost" ?disabled=${this.pwBusy} @click=${this.changePassword}>
        ${this.pwBusy ? html`<span class="spin"></span>Envoi…` : 'Changer mon mot de passe'}
      </button>
      <div class="alt"><a href="/" @click=${this.go}>Retour</a></div>
    </auth-card>`;
  }
}
