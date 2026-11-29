import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { openapiDrift } from '../scripts/openapi-drift.mjs';

// Vitest runs from the project root.
const snapshot = readFileSync(join(process.cwd(), 'openapi/openapi.json'), 'utf8');

/** The committed snapshot with one change made by `edit`, as a server change would make it. */
function serverWith(edit: (document: Record<string, Record<string, unknown>>) => void): string {
  const document = JSON.parse(snapshot) as Record<string, Record<string, unknown>>;
  edit(document);
  return JSON.stringify(document);
}

describe('the client drift gate against the server document (AC-10)', () => {
  it('passes when the server document is the snapshot, with or without a trailing newline', () => {
    // Act
    const same = openapiDrift(snapshot, snapshot);
    const printed = openapiDrift(snapshot, `${snapshot}\n`);

    // Assert
    expect(same.equal).toBe(true);
    expect(printed.equal).toBe(true);
  });

  it('fails on a changed operation and names it', () => {
    // Arrange
    const server = serverWith((document) => {
      const item = document.paths?.['/api/v1/server-info'] as { get: { summary?: string } };
      item.get.summary = 'changed by the server';
    });

    // Act
    const drift = openapiDrift(snapshot, server);

    // Assert
    expect(drift).toMatchObject({ equal: false, changed: ['GET /api/v1/server-info'] });
  });

  it('fails on an added and a removed operation and names both', () => {
    // Arrange
    const server = serverWith((document) => {
      const paths = document.paths as Record<string, unknown>;
      paths['/api/v1/brand-new'] = { post: { responses: {} } };
      delete paths['/api/v1/server-info'];
    });

    // Act
    const drift = openapiDrift(snapshot, server);

    // Assert
    expect(drift.added).toEqual(['POST /api/v1/brand-new']);
    expect(drift.removed).toEqual(['GET /api/v1/server-info']);
  });

  it('fails when only a schema changed', () => {
    // Arrange
    const server = serverWith((document) => {
      const schemas = document.components?.schemas as Record<string, unknown>;
      schemas.BrandNew = { type: 'object' };
    });

    // Act
    const drift = openapiDrift(snapshot, server);

    // Assert
    expect(drift).toMatchObject({ equal: false, otherChanges: true });
  });
});
