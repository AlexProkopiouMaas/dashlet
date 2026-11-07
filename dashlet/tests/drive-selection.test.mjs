import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isDriveVisible } from '../src/lib/drive-selection.ts';

test('all drives includes newly connected drives; custom selection keeps only selected detected drives', () => {
  const connected = ['C:\\ (Windows)', 'D:\\ (Data)', 'E:\\ (Removable)'];
  const shown = selection => connected.filter(name => isDriveVisible(name, selection));
  assert.deepEqual(shown({ all_drives: true, drives: [] }), connected);
  assert.deepEqual(shown({ all_drives: false, drives: [] }), []);
  assert.deepEqual(shown({ all_drives: false, drives: ['D:\\ (Data)', 'Z:\\ (Disconnected)'] }), ['D:\\ (Data)']);
  assert.deepEqual(shown({ all_drives: false, drives: ['D:\\ (Data)', 'D:\\ (Data)'] }), ['D:\\ (Data)']);
});
