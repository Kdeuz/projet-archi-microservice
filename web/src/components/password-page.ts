import { LitElement, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, NetworkError, setPassword } from '../lib/api.ts';
import { passwordError } from '../lib/validation.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';

/** Nouveau mot de passe : `/reset-password` (mode `reset`) et `/change-password` (mode `change`). */
@customElement('password-page')
export class PasswordPage extends LitElement {
  static styles = [sharedStyles];

  @property() mode: 'reset' | 'change' = 'reset';
  @state() private password = '';
  @state() private error = '';
  @state() private top = '';
  @state() private busy = false;
  @state() private done = false;
  @state() private stale = false;
  private token = new URLSearchParams(location.search).get('token') ?? '';

  connectedCallback() {
    super.connectedCallback();
    if (!this.token) this.stale = true;
  }

  protected firstUpdated() {
    this.shadowRoot?.querySelector<TextField>('text-field')?.focus();
  }

  private focusField() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field')?.focus());
  }

  private async submit(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.top = '';
    const err = passwordError(this.password);
    this.error = err ?? '';
    if (err) {
      this.focusField();
      return;
    }
    this.busy = true;
    try {
      await setPassword(this.token, this.password);
      this.done = true;
    } catch (err) {
      if (err instanceof NetworkError) this.top = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else if (err instanceof ApiError) {
        if (err.code === 'link_invalid' || err.status === 410) this.stale = true;
        else if (err.code === 'invalid_password' || err.status === 422) {
          this.error = 'Le mot de passe compte entre 4 et 15 caractères.';
          this.focusField();
        } else this.top = 'Une erreur est survenue. Réessaie.';
      } else throw err;
      if (this.top) this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
    } finally {
      this.busy = false;
    }
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    const reset = this.mode === 'reset';
    if (this.stale) {
      const href = reset ? '/forgot-password' : '/settings';
      return html`<auth-card centered>
        <div class="icon" aria-hidden="true">⏳</div>
        <h1>Lien expiré ou déjà utilisé</h1>
        <p class="sub">
          ${reset ? 'Demande un nouveau lien pour changer ton mot de passe.' : 'Demande un nouveau lien depuis Mon compte.'}
        </p>
        <a class="btn" href=${href} @click=${this.go}>${reset ? 'Demander un nouveau lien' : 'Aller à Mon compte'}</a>
      </auth-card>`;
    }
    if (this.done) {
      const href = reset ? '/login' : '/';
      return html`<auth-card centered>
        <div class="icon" aria-hidden="true">✅</div>
        <h1>Mot de passe changé</h1>
        <p class="sub" role="status">
          ${reset ? 'Tu peux maintenant te connecter.' : 'Mot de passe changé. Tes autres sessions sont fermées.'}
        </p>
        <a class="btn" href=${href} @click=${this.go}>${reset ? 'Se connecter' : 'Continuer'}</a>
      </auth-card>`;
    }
    return html`<auth-card>
      <form novalidate @submit=${this.submit}>
        <h1>${reset ? 'Nouveau mot de passe' : 'Changer de mot de passe'}</h1>
        <p class="sub">Choisis un mot de passe de 4 à 15 caractères.</p>
        ${this.top ? html`<div class="alert err" role="alert" tabindex="-1">${this.top}</div>` : nothing}
        <text-field
          name="password" label="Nouveau mot de passe" type="password" autocomplete="new-password"
          hint="4 à 15 caractères."
          .value=${this.password} .error=${this.error}
          @field-input=${(e: Event) => (this.password = (e.target as TextField).value)}
        ></text-field>
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Envoi…` : 'Enregistrer'}
        </button>
      </form>
    </auth-card>`;
  }
}
