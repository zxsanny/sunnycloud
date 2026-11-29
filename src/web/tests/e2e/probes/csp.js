// The AC-6 probe: one frame injected into the DOM, and a page that names a third-party host. The inline script of
// csp.html is the seeded violation; the test follows the third-party link itself (a navigation is not under CSP, so
// the network log, not the policy, has to see it).
const frame = document.createElement('iframe');
frame.src = 'about:blank';
frame.title = 'injected frame';
document.body.append(frame);
document.body.dataset.probeReady = 'true';
