import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parseChoice, resolve } from './theme.ts';

test('parseChoice', () => {
  assert.equal(parseChoice('light'), 'light');
  assert.equal(parseChoice('dark'), 'dark');
  assert.equal(parseChoice('system'), 'system');
  assert.equal(parseChoice(null), 'system');
  assert.equal(parseChoice('bleu'), 'system');
});

test('resolve', () => {
  assert.equal(resolve('light', true), 'light');
  assert.equal(resolve('light', false), 'light');
  assert.equal(resolve('dark', true), 'dark');
  assert.equal(resolve('dark', false), 'dark');
  assert.equal(resolve('system', true), 'light');
  assert.equal(resolve('system', false), 'dark');
});
