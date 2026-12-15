import { css } from 'lit';

export const sharedStyles = css`
  :host { display: block; }
  :focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
  h1 { font-size: 24px; line-height: 1.25; font-weight: 700; margin: 0 0 var(--s1); }
  .sub { color: var(--muted); margin: 0 0 var(--s5); font-size: 15px; }
  .hint { font-size: 13px; line-height: 1.4; color: var(--muted); margin-top: 6px; }
  .btn {
    width: 100%; height: 44px; border: 0; border-radius: var(--r-md);
    background: var(--accent); color: var(--on-accent); font: inherit; font-weight: 600;
    cursor: pointer; margin-top: var(--s5);
    display: flex; align-items: center; justify-content: center; gap: var(--s2);
    text-decoration: none;
  }
  .btn:hover { background: var(--accent-hover); }
  .btn[disabled] { opacity: 0.6; cursor: not-allowed; }
  .btn.ghost { background: transparent; border: 1px solid var(--border); color: var(--text); margin-top: var(--s3); }
  .btn.danger { background: transparent; border: 1px solid var(--danger); color: var(--danger); }
  .btn.danger:hover { background: color-mix(in srgb, var(--danger) 8%, transparent); }
  .alert { border-radius: var(--r-md); padding: var(--s3) 14px; font-size: 14px; margin-bottom: var(--s4); border: 1px solid; }
  .alert.err { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 40%, transparent); background: color-mix(in srgb, var(--danger) 8%, transparent); }
  .alert.warn { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 40%, transparent); background: color-mix(in srgb, var(--warn) 8%, transparent); }
  .alert.ok { color: var(--success); border-color: color-mix(in srgb, var(--success) 40%, transparent); background: color-mix(in srgb, var(--success) 8%, transparent); }
  /* tokens.css ne traverse pas le shadow DOM. */
  a { color: var(--link); }
  .alt { text-align: center; margin-top: 20px; font-size: 14px; color: var(--muted); }
  .link { background: none; border: 0; color: var(--link); cursor: pointer; font: inherit; text-decoration: underline; padding: 0; }
  .spin {
    width: 16px; height: 16px; border: 2px solid color-mix(in srgb, var(--on-accent) 40%, transparent); border-top-color: var(--on-accent);
    border-radius: 50%; animation: s 0.7s linear infinite; display: inline-block;
  }
  .spin.big { width: 32px; height: 32px; }
  @keyframes s { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation-duration: 2s; } }
  .center { text-align: center; }
  .icon { font-size: 40px; text-align: center; margin-bottom: var(--s2); }
`;
