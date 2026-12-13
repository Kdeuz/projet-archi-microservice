import { LitElement, css, html } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { ApiError, NetworkError, logout } from '../lib/api.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import { startLive } from '../lib/live.ts';
import './friends-panel.ts';

/** Accueil connecté : trois colonnes, une seule sous 700 px. */
@customElement('home-page')
export class HomePage extends LitElement {
  static styles = [
    sharedStyles,
    css`
      .home { display: grid; grid-template-columns: 72px 240px 1fr; min-height: 100vh; }
      .rail { background: #111214; padding: var(--s3); display: flex; flex-direction: column; gap: var(--s2); align-items: center; }
      .rail i { width: 48px; height: 48px; border-radius: 16px; background: var(--surface); display: block; }
      .rail i:first-child { background: var(--accent); }
      .side { background: #202225; padding: var(--s4); display: flex; flex-direction: column; }
      .side img { height: 28px; width: auto; align-self: flex-start; margin-bottom: var(--s4); }
      .me { margin-top: auto; display: flex; align-items: center; gap: 10px; background: #18191c; border-radius: var(--r-md); padding: var(--s2); }
      .av { width: 36px; height: 36px; border-radius: 9999px; background: var(--accent); display: grid; place-items: center; font-weight: 700; }
      .name { font-weight: 600; flex: 1; overflow: hidden; text-overflow: ellipsis; }
      .feed { display: flex; flex-direction: column; align-items: center; padding: var(--s5); color: var(--muted); overflow-y: auto; }
      .feed h2 { color: var(--text); margin: 0 0 6px; }
      .feed p, .hint { margin: 0; }
      .out { font-size: 13px; }
      @media (max-width: 700px) { .home { grid-template-columns: 1fr; } .rail, .side { display: none; } }
    `,
  ];

  @property() username = '';
  @state() private leaving = false;
  @state() private error = '';

  private stopLive?: () => void;

  connectedCallback() {
    super.connectedCallback();
    this.stopLive = startLive();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.stopLive?.();
    this.stopLive = undefined;
  }

  private async out() {
    this.stopLive?.();
    this.stopLive = undefined;
    this.leaving = true;
    this.error = '';
    try {
      await logout();
      navigate('/login');
    } catch (e) {
      this.leaving = false;
      this.stopLive ??= startLive();
      if (e instanceof NetworkError) this.error = 'Connexion impossible. Vérifie ton réseau et réessaie.';
      else if (e instanceof ApiError && e.code === 'unauthenticated') return; // le gestionnaire de session perdue a déjà navigué
      else this.error = 'Une erreur est survenue. Réessaie.';
    }
  }

  render() {
    return html`<div class="home">
      <nav class="rail" aria-label="Serveurs"><i></i><i></i></nav>
      <aside class="side">
        <img src="/brand/racconnect-sur-fond-sombre.png" alt="Racconnect" height="28" />
        <strong>Messages</strong>
        <p class="hint">Aucune conversation.</p>
        <div class="me">
          <div class="av" aria-hidden="true">${this.username.charAt(0).toUpperCase()}</div>
          <div class="name">${this.username}</div>
          <button class="link out" ?disabled=${this.leaving} @click=${this.out}>
            ${this.leaving ? '…' : 'Déconnexion'}
          </button>
        </div>
        ${this.error ? html`<div class="alert err" role="alert" style="margin:8px 0 0">${this.error}</div>` : ''}
      </aside>
      <section class="feed">
        <h2>Bienvenue, ${this.username}</h2>
        <friends-panel></friends-panel>
      </section>
    </div>`;
  }
}
