import js from '@eslint/js';
import { defineConfig } from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';
import svelteConfig from './svelte.config.js';

const NO_COOKIES = {
  object: 'document',
  property: 'cookie',
  message: 'The session is an HttpOnly cookie; the page never reads or writes cookies.',
};

export default defineConfig(
  { ignores: ['dist/', 'node_modules/', 'openapi/', 'wasm/', 'src/lib/api/generated/'] },
  js.configs.recommended,
  ts.configs.recommended,
  svelte.configs.recommended,
  svelte.configs.prettier,
  {
    languageOptions: {
      globals: { ...globals.browser, __APP_VERSION__: 'readonly', __VAULT_PAGE__: 'readonly' },
    },
  },
  {
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {
      parserOptions: {
        projectService: true,
        extraFileExtensions: ['.svelte'],
        parser: ts.parser,
        svelteConfig,
      },
    },
  },
  {
    files: [
      'scripts/**/*.mjs',
      'tests/**/*.mjs',
      'vite.config.ts',
      'eslint.config.js',
      'svelte.config.js',
    ],
    languageOptions: { globals: globals.node },
  },
  {
    // Bundle rules of the CSP and of the facade layout (task AZ-3935, AC-8).
    files: ['src/**/*.{ts,svelte}'],
    rules: {
      // style-src 'self': a style attribute from markup is blocked, and the rendered DOM stays free of
      // style attributes altogether (task AZ-3956, AC-4); a varying size is an SVG attribute (ProgressBar).
      'svelte/no-inline-styles': ['error', { allowTransitions: true }],
      'no-restricted-properties': ['error', NO_COOKIES],
      'no-restricted-globals': [
        'error',
        { name: 'fetch', message: 'Call the server through the facade of $lib/api.' },
        { name: 'XMLHttpRequest', message: 'Call the server through the facade of $lib/api.' },
        { name: 'EventSource', message: 'Call the server through the facade of $lib/api.' },
      ],
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            {
              // The kinds of live files have barrels of their own: each is loaded when its first file is opened.
              group: [
                '$lib/*/*',
                '!$lib/transfer/parts',
                '!$lib/files/names',
                '!$lib/live/sheet',
                '!$lib/live/room',
              ],
              message: 'Import a module through its barrel: $lib/<module>.',
            },
          ],
        },
      ],
    },
  },
  {
    // Keys of the vault are made of random bytes: only the browser's secure generator may give them (ST-19-4).
    files: ['src/lib/vault/**'],
    rules: {
      'no-restricted-properties': [
        'error',
        NO_COOKIES,
        { object: 'Math', property: 'random', message: 'Use randomFor of ./random.' },
      ],
    },
  },
  {
    files: ['src/lib/api/**', 'src/**/*.test.ts'],
    rules: { 'no-restricted-globals': 'off' },
  },
);
