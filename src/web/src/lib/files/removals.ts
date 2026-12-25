import type { NodeView } from '$lib/api';

/** A safety net on the removal memory: past it the oldest removal is forgotten first. */
const REMOVED_CAP = 5_000;
/** Where and for how long a row left the open folder. */
interface Removal {
  /** The feed position it left at. */
  seq: number;
  /** A row the store held (or this client deleted): kept until the folder is opened again, not only while a request is in flight. */
  held: boolean;
  /**
   * This client deleted the node. The delete answer carries no feed position (204), so an answer to a PATCH sent before
   * it cannot be ordered by `seq`: any PATCH answer for the node is stale. A pushed frame or a reload still is ordered
   * by `seq`, so the same node id brought back by another device (revive, restore) is listed again.
   */
  deleted: boolean;
}

/**
 * How a row left the open folder (moved away, deleted), by node id: an older answer or frame for that node is stale
 * and does not bring the row back. A `held` removal (a row the store held, or a node this client deleted, marked
 * `deleted`) lasts while the folder is open (a reload keeps it, an open drops it). Any other (the realtime feed
 * is account-wide) lasts only while a request that can still answer with an older row is in flight. One cap for all of
 * it, `REMOVED_CAP`, oldest first.
 */
export class Removals {
  private at = new Map<string, Removal>();

  get size() {
    return this.at.size;
  }

  has(nodeId: string) {
    return this.at.has(nodeId);
  }

  clear() {
    this.at.clear();
  }

  forget(nodeId: string) {
    this.at.delete(nodeId);
  }

  /** Records the position `nodeId` left at (the newer of two), newest last; `held` for a row the store held. */
  remember(nodeId: string, seq: number, held: boolean, deleted = false) {
    const before = this.at.get(nodeId);
    this.at.delete(nodeId);
    this.at.set(nodeId, {
      seq: Math.max(seq, before?.seq ?? seq),
      held: held || (before?.held ?? false),
      deleted: deleted || (before?.deleted ?? false),
    });
    for (const oldest of this.at.keys()) {
      if (this.at.size <= REMOVED_CAP) break;
      this.at.delete(oldest);
    }
  }

  /** No request is in flight: no older answer can arrive for a node the store did not hold. */
  settle() {
    for (const [nodeId, removal] of this.at) if (!removal.held) this.at.delete(nodeId);
  }

  /** True when `node` is not newer than the position at which its row left the open folder (or `answer` follows a delete here). */
  leftAfter(node: NodeView, answer = false): boolean {
    const removal = this.at.get(node.node_id);
    return removal !== undefined && ((answer && removal.deleted) || node.seq <= removal.seq);
  }
}
