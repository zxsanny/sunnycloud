// AZ-3947 AC-3 (G-10 narrowed): the open action decides by the server's media type, never by the file name. A name
// that claims an image does not make a file viewable, and a name that claims markup does not stop an allowlisted
// image from opening. The browser legs are tests/e2e/render-hostile.spec.ts.
import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { makeNode } from '../../../tests/support/treeServer';
import { folderStore } from '$lib/files';
import NameLink from './NameLink.svelte';

beforeEach(() => {
  folderStore.thumbs = {};
});
afterEach(() => {
  cleanup();
});

describe('the open action of a file name', () => {
  it.each([
    { name: 'x.png', media: 'text/html' },
    { name: 'photo.jpg', media: null },
    { name: 'picture.gif', media: 'application/xml' },
    { name: 'clip.mp4', media: 'text/javascript' },
    { name: 'scan.webp', media: 'application/pdf' },
    { name: 'logo.png', media: 'image/svg+xml' },
  ])(
    'offers $name served as $media as a download, whatever the name says',
    async ({ name, media }) => {
      // Arrange
      const node = makeNode({ name, kind: 'file', media_type: media });
      folderStore.thumbs[node.content_hash as string] = 'failed';
      const onopen = vi.fn();
      render(NameLink, { props: { node, onopen } });
      const link = screen.getByRole('link', { name });

      // Act
      await userEvent.setup().click(link);

      // Assert
      expect(link).toHaveAttribute('href', `/api/v1/nodes/${node.node_id}/content`);
      expect(link).toHaveAttribute('download', name);
      expect(screen.queryByRole('button', { name })).toBeNull();
      expect(onopen).not.toHaveBeenCalled();
    },
  );

  it.each([
    { name: 'page.html', media: 'image/png' },
    { name: 'script.js', media: 'image/jpeg' },
    { name: 'no-extension', media: 'IMAGE/WEBP; charset=binary' },
  ])('opens $name served as $media in the viewer', async ({ name, media }) => {
    // Arrange
    const node = makeNode({ name, kind: 'file', media_type: media });
    folderStore.thumbs[node.content_hash as string] = 'pending';
    const onopen = vi.fn();
    render(NameLink, { props: { node, onopen } });

    // Act
    await userEvent.setup().click(screen.getByRole('button', { name }));

    // Assert
    expect(onopen).toHaveBeenCalledWith(node);
    expect(screen.queryByRole('link', { name })).toBeNull();
  });
});
