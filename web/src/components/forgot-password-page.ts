import { LitElement, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, NetworkError, requestPasswordReset } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';
import './rate-limit.ts';

@customElement('forgot-password-page')
export class ForgotPasswordPage extends LitElement {
  static styles = [sharedStyles];

  @state() private email = '';
  @state() private error = '';
  @state() private top = '';
  @state() private busy = false;
  @state() private sent = false;
  @state() private wait = 0;

  protected firstUpdated() {
    this.shadowRoot?.querySelector<TextField>('text-field')?.focus();
  }

  private focusMessage() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.error = '';
    this.top = '';
    const email = this.email.trim();
    if (!email) {
      this.error = 'Saisis ton e-mail.';
      this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field')?.focus());
      return;
    }
    this.busy = true;
    try {
      await requestPasswordReset(email);
      this.sent = true;
    } catch (err) {
      if (err instanceof NetworkError) this.top = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else if (err instanceof ApiError) {
        if (err.code === 'rate_limited') this.wait = err.retryAfter ?? 60;
        else if (err.status === 422) this.error = 'Cette adresse e-mail n’est pas valable.';
        else this.top = 'Une erreur est survenue. Réessaie.';
      } else throw err;
      if (this.top) this.focusMessage();
    } finally {
      this.busy = false;
    }
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    if (this.sent) {
      return html`<auth-card centered>
        <div class="icon" aria-hidden="true">✉️</div>
        <h1>Vérifie ta boîte mail</h1>
        <p class="sub" role="status">Si un compte existe pour cette adresse, un lien vient d'y être envoyé.</p>
        <a class="btn ghost" href="/login" @click=${this.go}>Retour à la connexion</a>
      </auth-card>`;
    }
    if (this.wait > 0) {
      return html`<rate-limit .seconds=${this.wait} @done=${() => (this.wait = 0)}></rate-limit>`;
    }
    return html`<auth-card>
      <form novalidate @submit=${this.submit}>
        <h1>Mot de passe oublié</h1>
        <p class="sub">Donne ton e-mail : on t'envoie un lien pour en choisir un nouveau.</p>
        ${this.top ? html`<div class="alert err" role="alert" tabindex="-1">${this.top}</div>` : nothing}
        <text-field
          name="email" label="E-mail" type="email" autocomplete="email"
          .value=${this.email} .error=${this.error}
          @field-input=${(e: Event) => (this.email = (e.target as TextField).value)}
        ></text-field>
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Envoi…` : 'Envoyer le lien'}
        </button>
        <div class="alt"><a href="/login" @click=${this.go}>Retour à la connexion</a></div>
      </form>
    </auth-card>`;
  }
}
