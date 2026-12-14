import { css } from 'lit';

export const sharedStyles = css`
  :host { display: block; }
  :focus-visible { outline: 2px solid #fff; outline-offset: 2px; }
  h1 { font-size: 24px; line-height: 1.25; font-weight: 700; margin: 0 0 var(--s1); }
  .sub { color: var(--muted); margin: 0 0 var(--s5); font-size: 15px; }
  .hint { font-size: 13px; line-height: 1.4; color: var(--muted); margin-top: 6px; }
  .btn {
    width: 100%; height: 44px; border: 0; border-radius: var(--r-md);
    background: var(--accent); color: #fff; font: inherit; font-weight: 600;
    cursor: pointer; margin-top: var(--s5);
    display: flex; align-items: center; justify-content: center; gap: var(--s2);
    text-decoration: none;
  }
  .btn:hover { background: var(--accent-hover); }
  .btn[disabled] { opacity: 0.6; cursor: not-allowed; }
  .btn.ghost { background: transparent; border: 1px solid var(--border); color: var(--text); margin-top: var(--s3); }
  .btn.danger { background: transparent; border: 1px solid var(--danger); color: var(--danger); }
  .btn.danger:hover { background: #ff7b7b14; }
  .alert { border-radius: var(--r-md); padding: var(--s3) 14px; font-size: 14px; margin-bottom: var(--s4); border: 1px solid; }
  .alert.err { color: var(--danger); border-color: #ff7b7b66; background: #ff7b7b14; }
  .alert.warn { color: var(--warn); border-color: #f5c45166; background: #f5c45114; }
  .alert.ok { color: var(--success); border-color: #4ade8066; background: #4ade8014; }
  /* tokens.css ne traverse pas le shadow DOM. */
  a { color: var(--link); }
  .alt { text-align: center; margin-top: 20px; font-size: 14px; color: var(--muted); }
  .link { background: none; border: 0; color: var(--link); cursor: pointer; font: inherit; text-decoration: underline; padding: 0; }
  .spin {
    width: 16px; height: 16px; border: 2px solid #fff6; border-top-color: #fff;
    border-radius: 50%; animation: s 0.7s linear infinite; display: inline-block;
  }
  .spin.big { width: 32px; height: 32px; }
  @keyframes s { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation-duration: 2s; } }
  .center { text-align: center; }
  .icon { font-size: 40px; text-align: center; margin-bottom: var(--s2); }
`;
