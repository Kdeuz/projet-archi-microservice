import { LitElement, css, html, nothing } from 'lit';
import { customElement, property, query, state } from 'lit/decorators.js';
import { sharedStyles } from '../styles/shared.ts';

/** Champ avec libellé visible, erreur liée par `aria-describedby`, bouton Afficher/Masquer. */
@customElement('text-field')
export class TextField extends LitElement {
  @property() name = '';
  @property() label = '';
  @property() type = 'text';
  @property() value = '';
  @property() autocomplete = '';
  @property() error = '';
  @property() hint = '';
  @state() private shown = false;
  @query('input') private input!: HTMLInputElement;

  static styles = [
    sharedStyles,
    css`
      label {
        display: block; font-size: 12px; font-weight: 700; text-transform: uppercase;
        letter-spacing: 0.04em; color: var(--muted); margin: var(--s4) 0 6px;
      }
      .wrap { position: relative; }
      /* box-sizing : la règle globale de tokens.css ne traverse pas le shadow DOM. */
      input {
        box-sizing: border-box; width: 100%; height: 44px; background: var(--field); border: 1px solid var(--border);
        border-radius: var(--r-md); color: var(--text); padding: 0 var(--s3); font: inherit;
      }
      input[aria-invalid='true'] { border-color: var(--danger); }
      .toggle {
        position: absolute; right: 6px; top: 6px; height: 32px; background: none;
        border: 0; color: var(--muted); cursor: pointer; font: inherit; font-size: 14px;
      }
      .has-toggle input { padding-right: 90px; }
      .err { font-size: 13px; line-height: 1.4; color: var(--danger); margin-top: 6px; }
    `,
  ];

  focus() {
    this.input?.focus();
  }

  private onInput(e: Event) {
    this.value = (e.target as HTMLInputElement).value;
    // L'erreur disparaît à la prochaine saisie.
    this.error = '';
    this.dispatchEvent(new CustomEvent('field-input', { bubbles: true, composed: true }));
  }

  /** L'`<input>` vit dans le shadow DOM : le `<form>` hôte ne le voit pas, Entrée ne soumet rien sans ce relais. */
  private onKeydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.isComposing) return;
    const form = this.closest('form');
    if (!form) return;
    e.preventDefault();
    form.requestSubmit();
  }

  render() {
    const id = `f-${this.name}`;
    const isPw = this.type === 'password';
    const invalid = this.error !== '';
    return html`
      <label for=${id}>${this.label}</label>
      <div class="wrap ${isPw ? 'has-toggle' : ''}">
        <input
          id=${id}
          name=${this.name}
          type=${isPw && this.shown ? 'text' : this.type}
          autocomplete=${this.autocomplete || nothing}
          .value=${this.value}
          aria-invalid=${invalid ? 'true' : nothing}
          aria-describedby=${invalid || this.hint ? `${id}-d` : nothing}
          @input=${this.onInput}
          @keydown=${this.onKeydown}
        />
        ${isPw
          ? html`<button
              type="button"
              class="toggle"
              aria-label=${this.shown ? 'Masquer le mot de passe' : 'Afficher le mot de passe'}
              @click=${() => (this.shown = !this.shown)}
            >
              ${this.shown ? 'Masquer' : 'Afficher'}
            </button>`
          : nothing}
      </div>
      ${invalid
        ? html`<div class="err" id="${id}-d">${this.error}</div>`
        : this.hint
          ? html`<div class="hint" id="${id}-d">${this.hint}</div>`
          : nothing}
    `;
  }
}
