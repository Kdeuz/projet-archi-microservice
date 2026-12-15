import { LitElement, css, html } from 'lit';
import { customElement, property } from 'lit/decorators.js';
import { currentTheme } from '../lib/theme.ts';

/** Logo Racconnect, variante selon le thème actif. */
@customElement('brand-logo')
export class BrandLogo extends LitElement {
  @property({ type: Number }) height = 28;

  static styles = css`
    :host { display: block; }
    img { display: block; height: 100%; width: auto; margin: 0 auto; }
  `;

  private onTheme = () => this.requestUpdate();

  connectedCallback() {
    super.connectedCallback();
    window.addEventListener('theme-change', this.onTheme);
  }

  disconnectedCallback() {
    window.removeEventListener('theme-change', this.onTheme);
    super.disconnectedCallback();
  }

  render() {
    const src = currentTheme() === 'light'
      ? '/brand/racconnect-sur-fond-clair.png'
      : '/brand/racconnect-sur-fond-sombre.png';
    return html`<img src=${src} alt="Racconnect" height=${this.height} style="height:${this.height}px" />`;
  }
}
