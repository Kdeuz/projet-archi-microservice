// Routeur minimal sur `URLPattern`, avec l'API History.
export type RouteName = 'register' | 'login' | 'verify-email' | 'home' | 'not-found';

const patterns: [RouteName, URLPattern][] = [
  ['register', new URLPattern({ pathname: '/register' })],
  ['login', new URLPattern({ pathname: '/login' })],
  ['verify-email', new URLPattern({ pathname: '/verify-email' })],
  ['home', new URLPattern({ pathname: '/' })],
];

export function match(url: string): RouteName {
  for (const [name, p] of patterns) if (p.test(url)) return name;
  return 'not-found';
}

export function navigate(path: string, state?: unknown): void {
  history.pushState(state ?? null, '', path);
  dispatchEvent(new PopStateEvent('popstate'));
}
