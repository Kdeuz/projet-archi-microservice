export type ThemeChoice = 'system' | 'light' | 'dark';

const KEY = 'theme';
const QUERY = '(prefers-color-scheme: light)';

export function parseChoice(raw: string | null): ThemeChoice {
  return raw === 'light' || raw === 'dark' ? raw : 'system';
}

export function resolve(choice: ThemeChoice, systemPrefersLight: boolean): 'light' | 'dark' {
  if (choice === 'system') return systemPrefersLight ? 'light' : 'dark';
  return choice;
}

export function loadChoice(): ThemeChoice {
  try {
    return parseChoice(localStorage.getItem(KEY));
  } catch {
    return 'system';
  }
}

function notify(): void {
  window.dispatchEvent(new CustomEvent('theme-change'));
}

export function applyTheme(choice: ThemeChoice): void {
  const root = document.documentElement;
  if (choice === 'system') root.removeAttribute('data-theme');
  else root.setAttribute('data-theme', choice);
  try {
    localStorage.setItem(KEY, choice);
  } catch {
    /* navigation privée : choix non gardé */
  }
  notify();
}

/** Choix appliqué, lu sur la page : juste même sans localStorage. */
export function currentChoice(): ThemeChoice {
  return parseChoice(document.documentElement.getAttribute('data-theme'));
}

export function currentTheme(): 'light' | 'dark' {
  return resolve(currentChoice(), window.matchMedia(QUERY).matches);
}

export function watchSystemTheme(): void {
  window.matchMedia(QUERY).addEventListener('change', notify);
}
