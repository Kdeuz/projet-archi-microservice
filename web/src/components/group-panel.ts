import { LitElement, css, html, nothing } from 'lit';
import { customElement, property, state } from 'lit/decorators.js';
import {
  ApiError, addMember, excludeMember, friends, imageTicket, leaveSpace, setAddPolicy, setNickname, transferAdmin,
  updateSpace, uploadImage, type Friend, type ImageSlot, type Member, type Space,
} from '../lib/api.ts';
import { presenceLabel } from '../lib/friends.ts';
import { DELETED_USER } from '../lib/dm.ts';
import { addCandidates, canAdd, cleanText, GROUP_MAX, imageCheck, panelErrorText } from '../lib/group.ts';
import { sharedStyles } from '../styles/shared.ts';
import './text-field.ts';

interface PanelGroup {
  space: Space;
  members: Member[];
}

/** Écran des membres d'un groupe : liste, actions de membre et d'admin, réglages, départ. */
@customElement('group-panel')
export class GroupPanel extends LitElement {
  static styles = [
    sharedStyles,
    css`
      :host { display: block; text-align: left; color: var(--text); overflow-y: auto; flex: 1; }
      h3 { font-size: 16px; margin: var(--s4) 0 var(--s2); }
      ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--s2); }
      li { background: var(--surface); border-radius: var(--r-md); padding: var(--s2) var(--s3); }
      .who { display: flex; gap: var(--s2); align-items: baseline; flex-wrap: wrap; }
      .sub { color: var(--muted); font-size: 13px; }
      .tag { font-size: 12px; font-weight: 700; border: 1px solid var(--border); border-radius: 9999px; padding: 0 var(--s2); }
      .actions, .row { display: flex; gap: var(--s2); margin-top: 4px; align-items: center; flex-wrap: wrap; }
      .btn.small { width: auto; height: 32px; margin: 0; padding: 0 var(--s3); font-size: 13px; }
      select { background: var(--surface); color: var(--text); border: 1px solid var(--border); border-radius: var(--r-md); padding: var(--s2); font: inherit; }
    `,
  ];

  @property({ attribute: false }) group: PanelGroup | null = null;
  @property() myId = '';

  @state() private candidates: Friend[] = [];
  @state() private pick = '';
  @state() private nameDraft: string | null = null;
  @state() private successor = '';
  @state() private error = '';
  @state() private info = '';
  @state() private busy = false;

  connectedCallback() {
    super.connectedCallback();
    void friends().then((r) => (this.candidates = r.friends)).catch((e) => {
      if (!(e instanceof ApiError && e.status === 401)) this.error = panelErrorText(e);
    });
  }

  private done(left = false) {
    this.dispatchEvent(new CustomEvent('group-changed', { detail: { left }, bubbles: true, composed: true }));
  }

  /** Une action : erreur affichée, 401 laissé au gestionnaire de session. */
  private async act(fn: () => Promise<unknown>, ok = '', left = false, invalid?: string): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    this.error = '';
    this.info = '';
    try {
      await fn();
      this.info = ok;
      this.done(left);
      return true;
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) this.error = panelErrorText(e, invalid);
      return false;
    } finally {
      this.busy = false;
    }
  }

  private nickname(m: Member) {
    const g = this.group!;
    const v = prompt('Pseudo dans ce groupe (vide : retour au nom de compte)', m.nickname ?? '');
    if (v === null) return;
    const nick = cleanText(v);
    if (nick !== null && [...nick].length > 32) {
      this.error = '32 caractères au plus.';
      this.info = '';
      return;
    }
    void this.act(() => setNickname(g.space.space_id, m.user_id, nick), '', false, '32 caractères au plus.');
  }

  private exclude(m: Member) {
    if (!confirm(`Exclure ${m.nickname ?? m.username ?? 'ce membre'} du groupe ?`)) return;
    void this.act(() => excludeMember(this.group!.space.space_id, m.user_id));
  }

  private promote(m: Member) {
    if (!confirm(`Nommer ${m.nickname ?? m.username ?? 'ce membre'} admin ? Tu perdras tes droits d'admin.`)) return;
    void this.act(() => transferAdmin(this.group!.space.space_id, m.user_id));
  }

  private leave(admin: boolean) {
    if (!confirm('Quitter le groupe ?')) return;
    const succ = admin ? this.successor : '';
    void this.act(() => leaveSpace(this.group!.space.space_id, succ || undefined), '', true, 'Ce membre n\'est plus dans le groupe. Choisis un autre successeur.');
  }

  private async add() {
    if (!this.pick) return;
    const id = this.pick;
    if (await this.act(() => addMember(this.group!.space.space_id, id))) this.pick = '';
  }

  private saveName() {
    const g = this.group!;
    const name = cleanText(this.nameDraft ?? g.space.name ?? '');
    if (name !== null && [...name].length > 100) {
      this.error = '100 caractères au plus.';
      this.info = '';
      return;
    }
    void this.act(() => updateSpace(g.space.space_id, { name }), 'Nom enregistré.', false, '100 caractères au plus.').then((ok) => {
      if (ok) this.nameDraft = null;
    });
  }

  private async pickImage(slot: ImageSlot, input: HTMLInputElement) {
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    const bad = imageCheck(file, slot);
    if (bad) {
      this.error = bad;
      this.info = '';
      return;
    }
    const id = this.group!.space.space_id;
    await this.act(async () => {
      const t = await imageTicket(id, slot);
      const up = await uploadImage(t.upload_url, file);
      await updateSpace(id, slot === 'icon' ? { icon_file_id: up.file_id } : { background_file_id: up.file_id });
    }, slot === 'icon' ? 'Photo enregistrée.' : 'Fond enregistré.');
  }

  private clearImage(slot: ImageSlot) {
    const id = this.group!.space.space_id;
    void this.act(
      () => updateSpace(id, slot === 'icon' ? { icon_file_id: null } : { background_file_id: null }),
      slot === 'icon' ? 'Photo retirée.' : 'Fond retiré.',
    );
  }

  private row(m: Member, admin: boolean) {
    const mine = m.user_id === this.myId;
    const account = m.username ?? DELETED_USER;
    return html`<li>
      <div class="who">
        <strong>${m.nickname ?? account}</strong>
        ${m.nickname ? html`<span class="sub">${account}</span>` : nothing}
        ${m.is_admin ? html`<span class="tag">admin</span>` : nothing}
        <span class="sub">${presenceLabel(m.presence ?? null)}</span>
      </div>
      ${mine || admin
        ? html`<div class="actions">
            <button class="btn ghost small" ?disabled=${this.busy} @click=${() => this.nickname(m)}>${mine ? 'Mon pseudo' : 'Pseudo'}</button>
            ${admin && !mine
              ? html`<button class="btn ghost small" ?disabled=${this.busy} @click=${() => this.promote(m)}>Nommer admin</button>
                  <button class="btn ghost small" ?disabled=${this.busy} @click=${() => this.exclude(m)}>Exclure</button>`
              : nothing}
          </div>`
        : nothing}
    </li>`;
  }

  private imageRow(slot: ImageSlot, label: string, has: boolean) {
    return html`<div class="row">
      <label>${label} <input type="file" accept="image/jpeg,image/png" ?disabled=${this.busy}
        @change=${(e: Event) => void this.pickImage(slot, e.target as HTMLInputElement)} /></label>
      ${has ? html`<button class="btn ghost small" ?disabled=${this.busy} @click=${() => this.clearImage(slot)}>Retirer</button>` : nothing}
    </div>`;
  }

  render() {
    const g = this.group;
    if (!g) return nothing;
    const sp = g.space;
    const admin = sp.group?.admin_id === this.myId;
    const options = addCandidates(this.candidates, g.members);
    const others = g.members.filter((m) => m.user_id !== this.myId);
    return html`
      <h3 style="margin-top:0">Membres (${g.members.length})</h3>
      <ul>${g.members.map((m) => this.row(m, admin))}</ul>
      ${this.error ? html`<div class="alert err" role="alert">${this.error}</div>` : nothing}
      ${this.info ? html`<p class="sub" role="status">${this.info}</p>` : nothing}

      <h3>Ajouter un ami</h3>
      ${sp.member_count >= GROUP_MAX
        ? html`<p class="sub" role="status">Le groupe est complet (10 membres).</p>`
        : canAdd(sp, this.myId)
        ? html`<div class="row">
            <select aria-label="Ami à ajouter" .value=${this.pick} @change=${(e: Event) => (this.pick = (e.target as HTMLSelectElement).value)}>
              <option value="">Choisis un ami</option>
              ${options.map((f) => html`<option value=${f.user_id}>${f.username ?? DELETED_USER}</option>`)}
            </select>
            <button class="btn small" ?disabled=${this.busy || !this.pick} @click=${() => void this.add()}>Ajouter</button>
          </div>
          ${options.length === 0 ? html`<p class="sub">Aucun ami à ajouter.</p>` : nothing}`
        : html`<p class="sub">Seul l'admin ajoute des membres.</p>`}

      ${admin
        ? html`<h3>Réglages du groupe</h3>
            <div class="row">
              <select aria-label="Qui ajoute des membres" .value=${sp.group?.add_policy ?? 'admin_only'}
                ?disabled=${this.busy}
                @change=${(e: Event) => void this.act(() => setAddPolicy(sp.space_id, (e.target as HTMLSelectElement).value))}>
                <option value="admin_only" ?selected=${sp.group?.add_policy !== 'all_members'}>Seul l'admin ajoute</option>
                <option value="all_members" ?selected=${sp.group?.add_policy === 'all_members'}>Tout membre ajoute</option>
              </select>
            </div>
            <form @submit=${(e: Event) => { e.preventDefault(); this.saveName(); }}>
              <text-field name="space-name" label="Nom du groupe" .value=${this.nameDraft ?? sp.name ?? ''}
                hint="100 caractères au plus. Sans nom, le groupe porte les noms des membres."
                @field-input=${(e: Event) => { this.nameDraft = (e.target as HTMLElement & { value: string }).value; }}></text-field>
              <button class="btn ghost small" ?disabled=${this.busy}>Enregistrer</button>
            </form>
            ${this.imageRow('icon', 'Photo (JPEG ou PNG, 2 Mo)', !!sp.icon_file_id)}
            ${this.imageRow('background', 'Fond (JPEG ou PNG, 5 Mo)', !!sp.background_file_id)}`
        : nothing}

      <h3>Quitter</h3>
      <div class="row">
        ${admin && others.length > 0
          ? html`<select aria-label="Successeur" .value=${this.successor} @change=${(e: Event) => (this.successor = (e.target as HTMLSelectElement).value)}>
              <option value="">Le plus ancien membre devient admin</option>
              ${others.map((m) => html`<option value=${m.user_id}>${m.nickname ?? m.username ?? DELETED_USER}</option>`)}
            </select>`
          : nothing}
        <button class="btn ghost small" ?disabled=${this.busy} @click=${() => this.leave(admin && others.length > 0)}>Quitter le groupe</button>
      </div>
    `;
  }
}
