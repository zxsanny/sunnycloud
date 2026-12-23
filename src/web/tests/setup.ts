import '@testing-library/jest-dom/vitest';
import { beforeEach, vi } from 'vitest';
import { FakeSocket } from './support/fakeSocket';

// No test opens a real socket: every WebSocket is the hand-driven fake (tests/support/fakeSocket.ts). Stubbed before
// each test because tests call vi.unstubAllGlobals().
beforeEach(() => {
  vi.stubGlobal('WebSocket', FakeSocket);
});

// jsdom calls itself a browser of Apple; CodeMirror then takes a path for Safari that jsdom cannot walk.
Object.defineProperty(navigator, 'vendor', { value: '', configurable: true });

// Bun 1.4.5 answers `include` for the `credentials` of every Request, whatever it was made with. The tests check what
// the app asks for, so there a Request keeps the value it got.
if (new Request('http://localhost/', { credentials: 'omit' }).credentials !== 'omit') {
  const Native = globalThis.Request;
  globalThis.Request = class extends Native {
    override readonly credentials: RequestCredentials;

    constructor(input: RequestInfo | URL, init?: RequestInit) {
      super(input, init);
      this.credentials =
        init?.credentials ?? (input instanceof Native ? input.credentials : 'same-origin');
    }
  };
}
