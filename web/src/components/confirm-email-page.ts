import { LitElement, html } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, NetworkError, confirmEmailChange } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import './auth-card.ts';

@customElement('confirm-email-page')
export class ConfirmEmailPage extends LitElement {
  static styles = [sharedStyles];
  @state() private status: 'loading' | 'ok' | 'invalid' | 'taken' | 'error' | 'network' = 'loading';

  connectedCallback() {
    super.connectedCallback();
    const token = new URLSearchParams(location.search).get('token');
    if (!token) {
      this.status = 'invalid';
      return;
    }
    confirmEmailChange(token).then(
      () => (this.status = 'ok'),
      (e) =>
        (this.status =
          e instanceof ApiError && (e.code === 'link_invalid' || e.status === 410)
            ? 'invalid'
            : e instanceof ApiError && e.code === 'email_taken'
              ? 'taken'
              : e instanceof NetworkError
                ? 'network'
                : 'error'),
    );
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    switch (this.status) {
      case 'loading':
        return html`<auth-card centered>
          <div class="icon"><span class="spin big"></span></div>
          <h1 role="status">Confirmation en cours…</h1>
        </auth-card>`;
      case 'ok':
        return html`<auth-card centered>
          <div class="icon" aria-hidden="true">✅</div>
          <h1>Adresse e-mail changée</h1>
          <a class="btn" href="/" @click=${this.go}>Continuer</a>
        </auth-card>`;
      case 'taken':
        return html`<auth-card centered>
          <h1>Changement impossible</h1>
          <p class="sub" role="alert">Cette adresse est déjà utilisée.</p>
          <a class="btn ghost" href="/settings" @click=${this.go}>Aller à Mon compte</a>
        </auth-card>`;
      case 'network':
      case 'error':
        return html`<auth-card centered>
          <h1>Confirmation impossible</h1>
          <p class="sub" role="alert">
            ${this.status === 'network'
              ? 'Connexion impossible. Vérifie ton réseau et réessaie.'
              : 'Une erreur est survenue. Réessaie.'}
          </p>
          <a class="btn ghost" href="/settings" @click=${this.go}>Aller à Mon compte</a>
        </auth-card>`;
      default:
        return html`<auth-card centered>
          <div class="icon" aria-hidden="true">⏳</div>
          <h1>Lien expiré ou déjà utilisé</h1>
          <p class="sub">Ce lien ne fonctionne plus. Refais la demande depuis Mon compte.</p>
          <a class="btn" href="/settings" @click=${this.go}>Aller à Mon compte</a>
        </auth-card>`;
    }
  }
}
