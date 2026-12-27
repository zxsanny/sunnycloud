import type { NodeView } from '$lib/api';

/** A file that opens as a zip: by its name, since a zip is also what Word and Excel files are inside. */
export const isZip = (node: Pick<NodeView, 'kind' | 'name' | 'vault'>) =>
  node.kind === 'file' && /[^.]\.zip$/i.test(node.name);
