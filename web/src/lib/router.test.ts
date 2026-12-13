import { test } from 'node:test';
import assert from 'node:assert/strict';

// Node 24 n'a pas `URLPattern` en global : le test saute alors.
const has = typeof (globalThis as { URLPattern?: unknown }).URLPattern === 'function';

test('routes connues', { skip: !has }, async () => {
  const { match } = await import('./router.ts');
  assert.equal(match('http://x/register'), 'register');
  assert.equal(match('http://x/login'), 'login');
  assert.equal(match('http://x/verify-email?token=abc'), 'verify-email');
  assert.equal(match('http://x/'), 'home');
  assert.equal(match('http://x/reset-password'), 'not-found');
});
