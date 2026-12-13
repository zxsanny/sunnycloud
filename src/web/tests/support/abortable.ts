/** Requests a fake still holds unanswered and waits to see aborted. */
const onTheWire = new Set<Request>();

/**
 * Rejects the way a real fetch does: at once when the signal is already aborted, otherwise when it aborts.
 * A fake that only listens for the event never settles when the abort came before the request reached it.
 *
 * The request is held until then. A browser keeps a request on the wire alive, but Node's `Request.signal` follows the
 * caller's signal only while the `Request` object is reachable: after a garbage collection the abort never arrives.
 */
export function rejectWhenAborted(request: Request, reject: (reason: unknown) => void): void {
  const abort = () => {
    onTheWire.delete(request);
    reject(new DOMException('aborted', 'AbortError'));
  };
  if (request.signal.aborted) {
    abort();
    return;
  }
  onTheWire.add(request);
  request.signal.addEventListener('abort', abort, { once: true });
}
