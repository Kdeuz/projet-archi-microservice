import { LitElement, html } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { ApiError, NetworkError, verifyAccount } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import './auth-card.ts';

@customElement('verify-page')
export class VerifyPage extends LitElement {
  static styles = [sharedStyles];
  @state() private status: 'loading' | 'ok' | 'invalid' | 'error' | 'network' = 'loading';

  connectedCallback() {
    super.connectedCallback();
    const token = new URLSearchParams(location.search).get('token');
    if (!token) {
      this.status = 'invalid';
      return;
    }
    verifyAccount(token).then(
      () => (this.status = 'ok'),
      (e) =>
        (this.status =
          e instanceof ApiError && e.code === 'link_invalid' ? 'invalid' : e instanceof NetworkError ? 'network' : 'error'),
    );
  }

  private go(e: Event) {
    e.preventDefault();
    navigate('/login');
  }

  render() {
    switch (this.status) {
      case 'loading':
        return html`<auth-card centered>
          <div class="icon"><span class="spin big"></span></div>
          <h1 role="status">Activation en cours…</h1>
        </auth-card>`;
      case 'ok':
        return html`<auth-card centered>
          <div class="icon" aria-hidden="true">✅</div>
          <h1>Compte activé</h1>
          <p class="sub">Tu peux maintenant te connecter.</p>
          <a class="btn" href="/login" @click=${this.go}>Se connecter</a>
        </auth-card>`;
      case 'network':
      case 'error':
        return html`<auth-card centered>
          <h1>Activation impossible</h1>
          <p class="sub" role="alert">
            ${this.status === 'network'
              ? 'Connexion impossible. Vérifie ton réseau et réessaie.'
              : 'Une erreur est survenue. Réessaie.'}
          </p>
          <a class="btn ghost" href="/login" @click=${this.go}>Aller à la connexion</a>
        </auth-card>`;
      default:
        return html`<auth-card centered>
          <div class="icon" aria-hidden="true">⏳</div>
          <h1>Lien expiré ou déjà utilisé</h1>
          <p class="sub">Ce lien d'activation ne fonctionne plus. Connecte-toi : on t'en enverra un nouveau.</p>
          <a class="btn" href="/login" @click=${this.go}>Aller à la connexion</a>
        </auth-card>`;
    }
  }
}
