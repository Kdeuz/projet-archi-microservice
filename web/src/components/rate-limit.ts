import { LitElement, html } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { sharedStyles } from '../styles/shared.ts';
import './auth-card.ts';

/** Décompte d'attente : remplace le formulaire, émet `done` à zéro. */
@customElement('rate-limit')
export class RateLimit extends LitElement {
  static styles = [sharedStyles];
  @property({ type: Number }) seconds = 0;
  @state() private left = 0;
  private timer: ReturnType<typeof setInterval> | undefined;

  connectedCallback() {
    super.connectedCallback();
    this.left = this.seconds;
    this.timer = setInterval(() => {
      this.left -= 1;
      if (this.left <= 0) {
        clearInterval(this.timer);
        this.dispatchEvent(new CustomEvent('done'));
      }
    }, 1000);
  }

  disconnectedCallback() {
    clearInterval(this.timer);
    super.disconnectedCallback();
  }

  render() {
    return html`<auth-card>
      <div class="alert warn" role="alert">Trop de tentatives. Réessaie dans <b>${Math.max(this.left, 0)} s</b>.</div>
      <button class="btn" disabled>Patiente…</button>
    </auth-card>`;
  }
}
