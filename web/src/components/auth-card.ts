import { LitElement, css, html } from 'lit';
import { customElement, property } from 'lit/decorators.js';
import './brand-logo.ts';
import { sharedStyles } from '../styles/shared.ts';

/** Carte d'authentification : logo de 44 px en tête, contenu en slot. */
@customElement('auth-card')
export class AuthCard extends LitElement {
  @property({ type: Boolean, reflect: true }) centered = false;

  static styles = [
    sharedStyles,
    css`
      :host { width: 100%; max-width: 420px; }
      .card {
        background: var(--surface); border-radius: var(--r-lg); padding: var(--s6);
        box-shadow: 0 8px 32px var(--overlay);
      }
      :host([centered]) .card { text-align: center; }
      .logo { display: block; height: 44px; width: auto; margin: 0 auto var(--s5); }
      @media (max-width: 700px) { .card { padding: var(--s5); } }
    `,
  ];

  render() {
    return html`<div class="card">
      <brand-logo class="logo" .height=${44}></brand-logo>
      <slot></slot>
    </div>`;
  }
}
