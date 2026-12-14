import { LitElement, css, html } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { me, setSessionLostHandler } from '../lib/api.ts';
import { match, navigate, type RouteName } from '../lib/router.ts';
import './register-page.ts';
import './verify-page.ts';
import './login-page.ts';
import './home-page.ts';

@customElement('app-root')
export class AppRoot extends LitElement {
  static styles = css`
    :host { display: grid; place-items: center; min-height: 100vh; padding: var(--s5); }
    :host([home]) { display: block; padding: 0; }
  `;

  @state() private route: RouteName = 'login';
  @state() private username = '';
  @state() private userId = '';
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
    if (route === 'home') {
      this.probing = true;
      try {
        const user = await me();
        if (seq !== this.seq) return;
        this.username = user.username;
        this.userId = user.id;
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
      case 'home':
        return html`<home-page .username=${this.username} .userId=${this.userId}></home-page>`;
      default:
        return html`<login-page></login-page>`;
    }
  }
}
