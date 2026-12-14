import { LitElement, css, html } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import { DEFAULT_AVATAR, avatarUrl } from '../lib/api.ts';

/** Avatar rond : image du serveur, ou avatar par défaut. `alt` vide : le pseudo est écrit à côté. */
@customElement('user-avatar')
export class UserAvatar extends LitElement {
  static styles = css`
    :host { display: inline-block; flex: none; line-height: 0; }
    img { border-radius: 9999px; object-fit: cover; background: var(--surface, #25272b); display: block; }
  `;

  @property({ attribute: false }) fileId: string | null = null;
  @property({ type: Number }) size = 36;
  @state() private failed = false;

  willUpdate(changed: Map<string, unknown>) {
    if (changed.has('fileId')) this.failed = false;
  }

  render() {
    const src = this.failed ? DEFAULT_AVATAR : avatarUrl(this.fileId);
    return html`<img src=${src} alt="" width=${this.size} height=${this.size} @error=${() => (this.failed = true)} />`;
  }
}
