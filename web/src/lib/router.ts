// Routeur minimal sur `URLPattern`, avec l'API History.
export type RouteName =
  | 'register'
  | 'login'
  | 'verify-email'
  | 'forgot-password'
  | 'reset-password'
  | 'change-password'
  | 'confirm-email'
  | 'settings'
  | 'home'
  | 'invite'
  | 'not-found';

const patterns: [RouteName, URLPattern][] = [
  ['register', new URLPattern({ pathname: '/register' })],
  ['login', new URLPattern({ pathname: '/login' })],
  ['verify-email', new URLPattern({ pathname: '/verify-email' })],
  ['forgot-password', new URLPattern({ pathname: '/forgot-password' })],
  ['reset-password', new URLPattern({ pathname: '/reset-password' })],
  ['change-password', new URLPattern({ pathname: '/change-password' })],
  ['confirm-email', new URLPattern({ pathname: '/confirm-email' })],
  ['settings', new URLPattern({ pathname: '/settings' })],
  ['settings', new URLPattern({ pathname: '/settings/exports' })],
  ['home', new URLPattern({ pathname: '/' })],
  ['invite', new URLPattern({ pathname: '/invite/:code' })],
];

export function match(url: string): RouteName {
  for (const [name, p] of patterns) if (p.test(url)) return name;
  return 'not-found';
}

export function navigate(path: string, state?: unknown): void {
  history.pushState(state ?? null, '', path);
  dispatchEvent(new PopStateEvent('popstate'));
}
