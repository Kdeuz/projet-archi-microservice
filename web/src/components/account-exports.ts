import { LitElement, html, nothing } from 'lit';
import { customElement, state } from 'lit/decorators.js';
import { downloadExport, listExports, requestExport, type AccountExport } from '../lib/api.ts';
import { exportErrorText, exportStatusText, formatDeadline, inProgress } from '../lib/exports.ts';
import { sharedStyles } from '../styles/shared.ts';

/** Section « Mes données » : demande, état et téléchargement de l'export. */
@customElement('account-exports')
export class AccountExports extends LitElement {
  static styles = [sharedStyles];

  @state() private list: AccountExport[] = [];
  @state() private busy = false;
  @state() private downloading = '';
  @state() private notice = '';
  @state() private error = '';
  private timer: ReturnType<typeof setInterval> | undefined;

  connectedCallback() {
    super.connectedCallback();
    void this.reload();
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.stopPolling();
  }

  private stopPolling() {
    clearInterval(this.timer);
    this.timer = undefined;
  }

  private async reload() {
    try {
      this.list = (await listExports()).exports;
    } catch {
      // ignoré : essai suivant
    }
    if (!this.isConnected) return;
    if (inProgress(this.list)) {
      this.timer ??= setInterval(() => void this.reload(), 5000);
    } else this.stopPolling();
  }

  private fail(err: unknown) {
    const text = exportErrorText(err);
    if (text) {
      this.error = text;
      this.updateComplete.then(() => this.shadowRoot?.querySelector<HTMLElement>('.alert[role=alert]')?.focus());
    }
  }

  private async request() {
    if (this.busy) return;
    this.busy = true;
    this.notice = '';
    this.error = '';
    try {
      const { deadline_at } = await requestExport();
      this.notice = `Ton export sera prêt avant le ${formatDeadline(deadline_at)}. Un e-mail te préviendra.`;
      await this.reload();
    } catch (err) {
      this.fail(err);
    } finally {
      this.busy = false;
    }
  }

  private async download(id: string) {
    if (this.downloading) return;
    this.downloading = id;
    this.error = '';
    try {
      const url = URL.createObjectURL(await downloadExport(id));
      const a = Object.assign(document.createElement('a'), { href: url, download: 'export.zip' });
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (err) {
      this.fail(err);
    } finally {
      this.downloading = '';
    }
  }

  render() {
    const pending = inProgress(this.list);
    return html`<section>
      <h2>Mes données</h2>
      <p class="sub">Reçois une copie de tes données dans une archive ZIP.</p>
      ${this.notice ? html`<div class="alert ok" role="status">${this.notice}</div>` : nothing}
      ${this.error ? html`<div class="alert err" role="alert" tabindex="-1">${this.error}</div>` : nothing}
      <ul style="list-style:none;padding:0;margin:0">
        ${this.list.map(
          (e) => html`<li style="display:flex;align-items:center;justify-content:space-between;gap:var(--s3)">
            <span>${exportStatusText(e)}</span>
            ${e.status === 'ready'
              ? html`<button type="button" class="btn ghost" style="width:auto;padding:0 var(--s4)"
                  ?disabled=${this.downloading !== ''} @click=${() => this.download(e.export_id)}>
                  ${this.downloading === e.export_id ? html`<span class="spin"></span>Téléchargement…` : 'Télécharger'}
                </button>`
              : nothing}
          </li>`,
        )}
      </ul>
      <button type="button" class="btn ghost" ?disabled=${this.busy || pending} @click=${this.request}>
        ${this.busy ? html`<span class="spin"></span>Envoi…` : 'Exporter mes données'}
      </button>
    </section>`;
  }
}
