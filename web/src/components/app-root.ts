import { LitElement, css, html } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { me, setSessionLostHandler } from '../lib/api.ts';
import { match, navigate, type RouteName } from '../lib/router.ts';
import './register-page.ts';
import './verify-page.ts';
import './login-page.ts';
import './home-page.ts';
import './forgot-password-page.ts';
import './password-page.ts';
import './confirm-email-page.ts';
import './settings-page.ts';

@customElement('app-root')
export class AppRoot extends LitElement {
  static styles = css`
    :host { display: grid; place-items: center; min-height: 100vh; padding: var(--s5); }
    :host([home]) { display: block; padding: 0; }
  `;

  @state() private route: RouteName = 'login';
  @state() private username = '';
  @state() private userId = '';
  @state() private email = '';
  @state() private avatarFileId: string | null = null;
  private seq = 0;
  private probing = false;

  connectedCallback() {
    super.connectedCallback();
    setSessionLostHandler(() => {
      // Un visiteur sans session qui ouvre `/` va sur `/login` sans message.
      if (!this.probing) navigate('/login?expired=1');
    });
    addEventListener('popstate', this.sync);
    this.sync();
  }

  disconnectedCallback() {
    removeEventListener('popstate', this.sync);
    super.disconnectedCallback();
  }

  private sync = async () => {
    const seq = ++this.seq;
    let route = match(location.href);
    if (route === 'not-found') {
      history.replaceState(null, '', '/login');
      route = 'login';
    }
    if (route === 'home' || route === 'settings') {
      this.probing = true;
      try {
        const user = await me();
        if (seq !== this.seq) return;
        this.username = user.username;
        this.userId = user.id;
        this.email = user.email;
        this.avatarFileId = user.avatar_file_id;
      } catch {
        if (seq !== this.seq) return;
        history.replaceState(null, '', '/login');
        route = 'login';
      } finally {
        this.probing = false;
      }
    }
    this.toggleAttribute('home', route === 'home');
    this.route = route;
    document.title = 'Racconnect';
  };

  render() {
    switch (this.route) {
      case 'register':
        return html`<register-page></register-page>`;
      case 'verify-email':
        return html`<verify-page></verify-page>`;
      case 'forgot-password':
        return html`<forgot-password-page></forgot-password-page>`;
      case 'reset-password':
        return html`<password-page mode="reset"></password-page>`;
      case 'change-password':
        return html`<password-page mode="change"></password-page>`;
      case 'confirm-email':
        return html`<confirm-email-page></confirm-email-page>`;
      case 'settings':
        return html`<settings-page .email=${this.email} .username=${this.username} .avatarFileId=${this.avatarFileId}></settings-page>`;
      case 'home':
        return html`<home-page .username=${this.username} .userId=${this.userId} .avatarFileId=${this.avatarFileId}></home-page>`;
      default:
        return html`<login-page></login-page>`;
    }
  }
}
