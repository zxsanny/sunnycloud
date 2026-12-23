import { expect, test } from 'bun:test';

import { frame, messages } from '../src/frames.ts';

async function* pieces(bytes: Uint8Array, size: number) {
  for (let at = 0; at < bytes.length; at += size) yield bytes.slice(at, at + size);
}

test('messages come out whole, however the stream is cut', async () => {
  const sent = [
    { kind: 1, bytes: new Uint8Array([1, 2, 3, 4, 5, 6, 7]) },
    { kind: 16, bytes: new Uint8Array() },
    { kind: 17, bytes: new Uint8Array(300).fill(9) },
  ];
  const stream = Buffer.concat(sent.map(frame));

  for (const size of [1, 4, 7, stream.length]) {
    expect(await Array.fromAsync(messages(pieces(stream, size)))).toEqual(sent);
  }
});

test('an impossible length ends the talk', () => {
  expect(Array.fromAsync(messages(pieces(new Uint8Array([0, 0, 0, 0, 1]), 5)))).rejects.toThrow();
  expect(
    Array.fromAsync(messages(pieces(new Uint8Array([255, 255, 255, 255, 1]), 5))),
  ).rejects.toThrow();
});
