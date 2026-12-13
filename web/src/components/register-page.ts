import { LitElement, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, NetworkError, register } from '../lib/api.ts';
import { passwordError, usernameError } from '../lib/validation.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';
import './rate-limit.ts';

type Errs = { email: string; username: string; password: string };
const NO_ERRS: Errs = { email: '', username: '', password: '' };

@customElement('register-page')
export class RegisterPage extends LitElement {
  static styles = [sharedStyles];

  @state() private email = '';
  @state() private username = '';
  @state() private password = '';
  @state() private errs: Errs = NO_ERRS;
  @state() private top = '';
  @state() private busy = false;
  @state() private sent = false;
  @state() private wait = 0;

  protected firstUpdated() {
    this.shadowRoot?.querySelector<TextField>('text-field')?.focus();
  }

  private focusFirstError() {
    this.updateComplete.then(() => {
      const fields = [...(this.shadowRoot?.querySelectorAll<TextField>('text-field') ?? [])];
      fields.find((f) => f.error)?.focus();
    });
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    const errs: Errs = {
      email: this.email.trim() ? '' : 'Saisis ton e-mail.',
      username: usernameError(this.username) ?? '',
      password: passwordError(this.password) ?? '',
    };
    this.top = '';
    if (errs.email || errs.username || errs.password) {
      this.errs = errs;
      this.focusFirstError();
      return;
    }
    this.errs = NO_ERRS;
    this.busy = true;
    try {
      await register(this.email.trim(), this.username, this.password);
      this.sent = true;
    } catch (err) {
      this.handle(err);
    } finally {
      this.busy = false;
    }
  }

  private handle(err: unknown) {
    if (err instanceof NetworkError) {
      this.top = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      return;
    }
    if (!(err instanceof ApiError)) throw err;
    const errs = { ...NO_ERRS };
    if (err.code === 'username_taken') {
      errs.username = 'Ce pseudo est déjà pris.';
    } else if (err.code === 'rate_limited') {
      this.wait = err.retryAfter ?? 60;
      return;
    } else if (err.status === 422) {
      const fields = err.errors.filter((x) => x.field && x.field in errs);
      for (const x of fields) {
        const f = x.field as keyof Errs;
        errs[f] =
          f === 'username'
            ? 'Le pseudo compte entre 3 et 15 caractères, avec a-z, 0-9, _ et . seulement.'
            : f === 'password'
              ? 'Le mot de passe compte entre 4 et 15 caractères.'
              : 'Cette adresse e-mail n’est pas valable.';
      }
      if (fields.length === 0) {
        if (err.code === 'invalid_username') errs.username = 'Ce pseudo n’est pas valable.';
        else if (err.code === 'invalid_password') errs.password = 'Ce mot de passe n’est pas valable.';
        else this.top = 'Les informations saisies ne sont pas valables.';
      }
    } else {
      this.top = 'Une erreur est survenue. Réessaie.';
    }
    this.errs = errs;
    this.focusFirstError();
  }

  render() {
    if (this.sent) {
      return html`<auth-card centered>
        <div class="icon" aria-hidden="true">✉️</div>
        <h1>Vérifie ta boîte mail</h1>
        <p class="sub" role="status">
          Si cette adresse peut créer un compte, un lien d'activation vient d'y être envoyé. Il est
          valable 24 h.
        </p>
        <a class="btn ghost" href="/login" @click=${this.go}>Retour à la connexion</a>
      </auth-card>`;
    }
    if (this.wait > 0) {
      return html`<rate-limit .seconds=${this.wait} @done=${() => (this.wait = 0)}></rate-limit>`;
    }
    return html`<auth-card>
      <form novalidate @submit=${this.submit}>
        <h1>Créer un compte</h1>
        <p class="sub">Rejoins la messagerie en une minute.</p>
        ${this.top ? html`<div class="alert err" role="alert">${this.top}</div>` : nothing}
        <text-field
          name="email" label="E-mail" type="email" autocomplete="email"
          .value=${this.email} .error=${this.errs.email}
          @field-input=${(e: Event) => (this.email = (e.target as TextField).value)}
        ></text-field>
        <text-field
          name="username" label="Pseudo" autocomplete="username"
          hint="3 à 15 caractères : a-z, 0-9, _ et ."
          .value=${this.username} .error=${this.errs.username}
          @field-input=${(e: Event) => (this.username = (e.target as TextField).value)}
        ></text-field>
        <text-field
          name="password" label="Mot de passe" type="password" autocomplete="new-password"
          hint="4 à 15 caractères."
          .value=${this.password} .error=${this.errs.password}
          @field-input=${(e: Event) => (this.password = (e.target as TextField).value)}
        ></text-field>
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Création…` : 'Créer mon compte'}
        </button>
        <div class="alt">Déjà un compte ? <a href="/login" @click=${this.go}>Se connecter</a></div>
      </form>
    </auth-card>`;
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }
}
