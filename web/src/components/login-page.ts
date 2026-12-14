import { LitElement, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, NetworkError, login, resendVerification } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { isEmail } from '../lib/validation.ts';
import { navigate } from '../lib/router.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';
import './rate-limit.ts';

@customElement('login-page')
export class LoginPage extends LitElement {
  static styles = [sharedStyles];

  @state() private identifier = '';
  @state() private password = '';
  @state() private error = '';
  @state() private unverified = false;
  @state() private resent = false;
  @state() private resendEmail = '';
  @state() private resendError = '';
  @state() private busy = false;
  @state() private wait = 0;
  private expired = new URLSearchParams(location.search).has('expired');
  private deleted = new URLSearchParams(location.search).has('deleted');

  protected firstUpdated() {
    this.shadowRoot?.querySelector<TextField>('text-field')?.focus();
  }

  private focusMessage() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.expired = false;
    this.deleted = false;
    this.error = '';
    this.unverified = false;
    const id = this.identifier.trim();
    if (!id || !this.password) {
      this.error = 'Saisis ton identifiant et ton mot de passe.';
      this.focusMessage();
      return;
    }
    this.busy = true;
    try {
      await login(id, this.password);
      navigate('/');
      return;
    } catch (err) {
      if (err instanceof NetworkError) this.error = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else if (err instanceof ApiError) {
        if (err.code === 'invalid_credentials') this.error = 'Identifiant ou mot de passe incorrect.';
        else if (err.code === 'account_unverified') this.unverified = true;
        else if (err.code === 'rate_limited') this.wait = err.retryAfter ?? 60;
        else this.error = 'Une erreur est survenue. Réessaie.';
      } else throw err;
      this.focusMessage();
    } finally {
      this.busy = false;
    }
  }

  private async resend() {
    const id = this.identifier.trim();
    // Le renvoi attend une adresse : un pseudo impose de la demander.
    const email = isEmail(id) ? id : this.resendEmail.trim();
    if (!email) {
      this.resendError = 'Saisis ton e-mail.';
      return;
    }
    try {
      await resendVerification(email);
      this.resent = true;
    } catch (err) {
      if (err instanceof ApiError && err.code === 'rate_limited') {
        this.unverified = false;
        this.wait = err.retryAfter ?? 60;
      } else if (err instanceof NetworkError) this.error = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else this.error = 'Une erreur est survenue. Réessaie.';
    }
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    if (this.resent) {
      return html`<auth-card centered>
        <div class="icon" aria-hidden="true">✉️</div>
        <h1>Nouveau lien envoyé</h1>
        <p class="sub" role="status">
          Si ce compte existe et n'est pas activé, un nouveau lien vient d'être envoyé.
        </p>
        <button class="btn ghost" @click=${() => ((this.resent = false), (this.unverified = false))}>Retour</button>
      </auth-card>`;
    }
    if (this.wait > 0) {
      return html`<rate-limit .seconds=${this.wait} @done=${() => (this.wait = 0)}></rate-limit>`;
    }
    return html`<auth-card>
      <form novalidate @submit=${this.submit}>
        <h1>Content de te revoir</h1>
        <p class="sub">Connecte-toi pour retrouver tes conversations.</p>
        ${this.deleted ? html`<div class="alert ok" role="status">Ton compte est supprimé.</div>` : nothing}
        ${this.expired ? html`<div class="alert warn" role="status">Ta session a expiré. Reconnecte-toi.</div>` : nothing}
        ${this.error ? html`<div class="alert err" role="alert" tabindex="-1">${this.error}</div>` : nothing}
        ${this.unverified
          ? html`<div class="alert warn" role="alert" tabindex="-1">
              Ce compte n'est pas encore activé. Active-le avec le lien reçu par e-mail.
              <button type="button" class="link" @click=${this.resend}>Recevoir un nouveau lien</button>
              ${isEmail(this.identifier.trim())
                ? nothing
                : html`<text-field
                    name="resend-email" label="E-mail du compte" type="email" autocomplete="email"
                    .value=${this.resendEmail} .error=${this.resendError}
                    @field-input=${(e: Event) => (this.resendEmail = (e.target as TextField).value)}
                  ></text-field>`}
            </div>`
          : nothing}
        <text-field
          name="identifier" label="E-mail ou pseudo" autocomplete="username"
          .value=${this.identifier}
          @field-input=${(e: Event) => (this.identifier = (e.target as TextField).value)}
        ></text-field>
        <text-field
          name="password" label="Mot de passe" type="password" autocomplete="current-password"
          .value=${this.password}
          @field-input=${(e: Event) => (this.password = (e.target as TextField).value)}
        ></text-field>
        <div class="alt"><a href="/forgot-password" @click=${this.go}>Mot de passe oublié ?</a></div>
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Connexion…` : 'Se connecter'}
        </button>
        <div class="alt">Pas de compte ? <a href="/register" @click=${this.go}>Créer un compte</a></div>
      </form>
    </auth-card>`;
  }
}
