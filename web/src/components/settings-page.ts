import { LitElement, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import {
  ApiError, NetworkError, avatarTicket, changeUsername, requestEmailChange, requestPasswordChange, uploadFile,
} from '../lib/api.ts';
import { avatarSizeError, usernameError } from '../lib/validation.ts';
import { sharedStyles } from '../styles/shared.ts';
import { navigate } from '../lib/router.ts';
import { applyTheme, currentChoice, parseChoice } from '../lib/theme.ts';
import type { TextField } from './text-field.ts';
import './auth-card.ts';
import './text-field.ts';
import './rate-limit.ts';
import './user-avatar.ts';
import './account-exports.ts';
import './delete-account.ts';

/** « Mon compte » : profil (pseudo, avatar), e-mail et mot de passe. */
@customElement('settings-page')
export class SettingsPage extends LitElement {
  static styles = [sharedStyles];

  @property() email = '';
  @property() username = '';
  @property({ attribute: false }) avatarFileId: string | null = null;
  @state() private name = '';
  @state() private nameError = '';
  @state() private nameBusy = false;
  @state() private nameSaved = false;
  @state() private avatar: string | null = null;
  @state() private avatarBusy = false;
  @state() private avatarError = '';
  @state() private avatarSaved = false;
  @state() private newEmail = '';
  @state() private error = '';
  @state() private top = '';
  @state() private busy = false;
  @state() private pwBusy = false;
  @state() private emailSent = '';
  @state() private pwSent = false;
  @state() private wait = 0;

  willUpdate(changed: Map<string, unknown>) {
    if (changed.has('username')) this.name = this.username;
    if (changed.has('avatarFileId')) this.avatar = this.avatarFileId;
  }

  private focusMessage() {
    this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
  }

  private fail(err: unknown, target: 'email' | 'username' | 'avatar' | null) {
    if (err instanceof NetworkError) this.top = 'Connexion impossible. Vérifie ton réseau et réessaie.';
    else if (err instanceof ApiError) {
      if (err.code === 'unauthenticated') return; // le gestionnaire de session perdue a déjà navigué
      if (err.code === 'rate_limited') {
        this.wait = err.retryAfter ?? 60;
        return;
      }
      if (target === 'username' && err.code === 'username_taken') this.nameError = 'Ce pseudo est déjà pris.';
      else if (target === 'username' && err.code === 'invalid_username') this.nameError = 'Ce pseudo n’est pas valable.';
      else if (target === 'avatar' && (err.code === 'file_too_large' || err.status === 413)) this.avatarError = avatarSizeError(Infinity)!;
      else if (target === 'avatar' && (err.code === 'unsupported_type' || err.status === 415)) {
        this.avatarError = 'Seules les images JPEG et PNG sont acceptées.';
      } else if (target === 'email' && err.code === 'email_taken') this.error = 'Cette adresse est déjà utilisée.';
      else if (target === 'email' && err.status === 422) this.error = 'Cette adresse e-mail n’est pas valable.';
      else this.top = 'Une erreur est survenue. Réessaie.';
    } else throw err;
    if (this.top || (target === 'avatar' && this.avatarError)) this.focusMessage();
    else if (target === 'username' || target === 'email') {
      const name = target === 'username' ? 'username' : 'new-email';
      this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>(`text-field[name=${name}]`)?.focus());
    }
  }

  private async submitUsername(e: Event) {
    e.preventDefault();
    if (this.nameBusy) return;
    this.nameError = '';
    this.top = '';
    this.nameSaved = false;
    const value = this.name.trim();
    const invalid = usernameError(value);
    if (invalid) {
      this.nameError = invalid;
      this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field[name=username]')?.focus());
      return;
    }
    this.nameBusy = true;
    try {
      const user = await changeUsername(value);
      this.name = user.username;
      this.nameSaved = true;
    } catch (err) {
      this.fail(err, 'username');
    } finally {
      this.nameBusy = false;
    }
  }

  private async pickAvatar(e: Event) {
    const input = e.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || this.avatarBusy) return;
    this.top = '';
    this.avatarError = '';
    this.avatarSaved = false;
    const tooBig = avatarSizeError(file.size);
    if (tooBig) {
      this.avatarError = tooBig;
      this.focusMessage();
      return;
    }
    this.avatarBusy = true;
    try {
      const ticket = await avatarTicket();
      const { file_id } = await uploadFile(ticket.upload_url, file);
      this.avatar = file_id;
      this.avatarSaved = true;
    } catch (err) {
      this.fail(err, err instanceof ApiError && err.status === 403 ? null : 'avatar');
    } finally {
      this.avatarBusy = false;
    }
  }

  private async submitEmail(e: Event) {
    e.preventDefault();
    if (this.busy) return;
    this.error = '';
    this.top = '';
    this.emailSent = '';
    const value = this.newEmail.trim();
    if (!value) {
      this.error = 'Saisis ta nouvelle adresse.';
      this.updateComplete.then(() => this.shadowRoot?.querySelector<TextField>('text-field[name=new-email]')?.focus());
      return;
    }
    this.busy = true;
    try {
      await requestEmailChange(value);
      this.emailSent = value;
      this.newEmail = '';
    } catch (err) {
      this.fail(err, 'email');
    } finally {
      this.busy = false;
    }
  }

  private async changePassword() {
    if (this.pwBusy) return;
    this.top = '';
    this.pwSent = false;
    this.pwBusy = true;
    try {
      await requestPasswordChange();
      this.pwSent = true;
    } catch (err) {
      this.fail(err, null);
    } finally {
      this.pwBusy = false;
    }
  }

  protected firstUpdated() {
    if (location.pathname === '/settings/exports') {
      requestAnimationFrame(() => this.shadowRoot?.querySelector('account-exports')?.scrollIntoView());
    }
  }

  private go(e: Event) {
    e.preventDefault();
    navigate((e.currentTarget as HTMLAnchorElement).getAttribute('href')!);
  }

  render() {
    if (this.wait > 0) {
      return html`<rate-limit .seconds=${this.wait} @done=${() => (this.wait = 0)}></rate-limit>`;
    }
    return html`<auth-card>
      <h1>Mon compte</h1>
      ${this.top ? html`<div class="alert err" role="alert" tabindex="-1">${this.top}</div>` : nothing}
      <h2>Apparence</h2>
      <label style="display:flex;align-items:center;justify-content:space-between;gap:var(--s3);margin-bottom:var(--s4)">Thème
        <select style="background:var(--field);color:var(--text);border:1px solid var(--border);border-radius:var(--r-md);padding:var(--s2);font:inherit"
          @change=${(e: Event) => applyTheme(parseChoice((e.target as HTMLSelectElement).value))}>
          <option value="system" ?selected=${currentChoice() === 'system'}>Système</option>
          <option value="light" ?selected=${currentChoice() === 'light'}>Clair</option>
          <option value="dark" ?selected=${currentChoice() === 'dark'}>Sombre</option>
        </select>
      </label>
      <h2>Profil</h2>
      <div style="display:flex;align-items:center;gap:var(--s4);margin-bottom:var(--s3)">
        <user-avatar .fileId=${this.avatar} .size=${72}></user-avatar>
        <button type="button" class="btn ghost" ?disabled=${this.avatarBusy}
          @click=${() => this.shadowRoot?.querySelector<HTMLInputElement>('input[type=file]')?.click()}>
          ${this.avatarBusy ? html`<span class="spin"></span>Envoi…` : 'Changer d’avatar'}
        </button>
        <input type="file" accept="image/png,image/jpeg" hidden @change=${this.pickAvatar} />
      </div>
      ${this.avatarError ? html`<div class="alert err" role="alert" tabindex="-1">${this.avatarError}</div>` : nothing}
      ${this.avatarSaved ? html`<div class="alert ok" role="status">Avatar changé.</div>` : nothing}
      <form novalidate @submit=${this.submitUsername}>
        <text-field
          name="username" label="Pseudo" autocomplete="username"
          .value=${this.name} .error=${this.nameError}
          @field-input=${(e: Event) => (this.name = (e.target as TextField).value)}
        ></text-field>
        ${this.nameSaved ? html`<div class="alert ok" role="status">Pseudo changé.</div>` : nothing}
        <button class="btn" ?disabled=${this.nameBusy}>
          ${this.nameBusy ? html`<span class="spin"></span>Envoi…` : 'Enregistrer le pseudo'}
        </button>
      </form>
      <p class="sub">Adresse actuelle : <strong>${this.email}</strong></p>
      <form novalidate @submit=${this.submitEmail}>
        <text-field
          name="new-email" label="Nouvelle adresse e-mail" type="email" autocomplete="email"
          .value=${this.newEmail} .error=${this.error}
          @field-input=${(e: Event) => (this.newEmail = (e.target as TextField).value)}
        ></text-field>
        ${this.emailSent
          ? html`<div class="alert ok" role="status">
              Un lien de confirmation vient d'être envoyé à ${this.emailSent}.
            </div>`
          : nothing}
        <button class="btn" ?disabled=${this.busy}>
          ${this.busy ? html`<span class="spin"></span>Envoi…` : 'Changer mon adresse'}
        </button>
      </form>
      ${this.pwSent
        ? html`<div class="alert ok" role="status">Un lien vient d'être envoyé à ton adresse e-mail.</div>`
        : nothing}
      <button type="button" class="btn ghost" ?disabled=${this.pwBusy} @click=${this.changePassword}>
        ${this.pwBusy ? html`<span class="spin"></span>Envoi…` : 'Changer mon mot de passe'}
      </button>
      <account-exports></account-exports>
      <delete-account></delete-account>
      <div class="alt"><a href="/" @click=${this.go}>Retour</a></div>
    </auth-card>`;
  }
}
