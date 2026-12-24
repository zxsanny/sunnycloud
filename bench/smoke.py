"""Smoke walk of loop 33 with the real daemon against the real server: python3 bench/smoke.py DAEMON"""
import filecmp, os, signal, subprocess, sys, time
sys.path.insert(0, os.path.dirname(__file__))
import agent
DAEMON, TEMP = sys.argv[1], '.sunnycloud-tmp-'
passed = failed = 0
class Device:
    def __init__(self, name):
        self.home, self.files = f'/bench/c/{name}', f'/bench/c/{name}/files'
        os.makedirs(f'{self.home}/run', mode=0o700); os.makedirs(self.files); self.start()
        agent.login(self.home)
    def start(self):
        env = {k: v for k, v in os.environ.items() if k != 'DBUS_SESSION_BUS_ADDRESS'}
        env |= {'HOME': self.home, 'XDG_RUNTIME_DIR': f'{self.home}/run'}
        self.proc = subprocess.Popen([DAEMON], env=env, stdin=subprocess.DEVNULL, stdout=open(f'{self.home}/out', 'a'), stderr=subprocess.STDOUT)
    def kill(self): self.proc.send_signal(signal.SIGKILL); self.proc.wait()
    def pair(self, server): agent.pair(self.home, self.files, server)
def walk(d):
    return {os.path.relpath(f'{r}/{f}', d): f'{r}/{f}' for r, _, fs in os.walk(d) for f in fs if f != '.sunnycloud'}
def real(d): return {k: v for k, v in walk(d).items() if not os.path.basename(k).startswith('.')}
def temps(d): return [k for k in walk(d) if TEMP in k]
def until(what, test, limit=120):
    end = time.time() + limit
    while time.time() < end:
        if test(): return
        time.sleep(.1)
    raise AssertionError(f'{what}: not within {limit} s')
def same(a, b): return os.path.exists(a) and os.path.exists(b) and filecmp.cmp(a, b, shallow=False)
def check(title, step):
    global passed, failed
    t = time.time()
    try: result = step(); passed += 1; print(f'PASS ({time.time()-t:.1f} s) {title}: {result}', flush=True)
    except Exception as e: failed += 1; print(f'FAIL ({time.time()-t:.1f} s) {title}: {e!r}', flush=True)
SRC = '/bench/src/n2000'
def killed():
    d = Device('kill'); d.pair('/n2000'); seen = []
    for goal in (300, 1100):
        until('files arrive', lambda: len(real(d.files)) >= goal); d.kill()
        there = real(d.files); seen.append((len(there), len(temps(d.files))))
        assert len(there) < 2000, 'the kill came too late'
        bad = [k for k, v in there.items() if not same(v, f'{SRC}/{k}')]
        assert not bad, f'broken under the real name: {bad[:3]}'
        d.start()
    until('the rest arrives', lambda: len(real(d.files)) == 2000); time.sleep(2)
    bad = [k for k, v in real(d.files).items() if not same(v, f'{SRC}/{k}')]
    assert not bad and not temps(d.files), (bad[:3], temps(d.files)[:3])
    d.kill(); return f'killed at (files, temp files) {seen}; all 2,000 files right in the end, no temp file left'
def two_devices():
    a, b = Device('a'), Device('b'); a.pair('/n200'); b.pair('/n200')
    until('both have the files', lambda: len(real(a.files)) == len(real(b.files)) == 200); time.sleep(3)
    names = sorted(real(a.files))
    with open(f'{a.files}/{names[0]}', 'wb') as f: f.write(b'edited on a')
    os.remove(f'{b.files}/{names[1]}'); os.makedirs(f'{a.files}/fresh')
    for i in range(100):
        with open(f'{a.files}/fresh/{i}.txt', 'wb') as f: f.write(b'%d' % i * 50)
    until('both are the same', lambda: set(real(a.files)) == set(real(b.files)) and len(real(a.files)) == 299
          and all(same(v, f'{b.files}/{k}') for k, v in real(a.files).items()))
    assert open(f'{b.files}/{names[0]}', 'rb').read() == b'edited on a'
    a.kill(); b.kill(); return 'an edit, a delete and 100 new files reached the other computer'
def own_file():
    d = Device('own'); d.pair('/n2000'); mine = b'made by the user during the download'
    until('files arrive', lambda: len(real(d.files)) >= 200); made = None
    for k in sorted(walk(SRC), reverse=True):
        if os.path.isdir(os.path.dirname(f'{d.files}/{k}')):
            try:
                with open(f'{d.files}/{k}', 'xb') as f: f.write(mine)
                made = k; break
            except FileExistsError: pass
    assert made, 'no free name was left'
    until('all files arrive', lambda: len(real(d.files)) >= 2001); time.sleep(3)
    holders = [k for k, v in real(d.files).items() if open(v, 'rb').read(64) == mine]
    others = [k for k, v in real(d.files).items() if same(v, f'{SRC}/{made}')]
    assert holders and others, (made, holders, others)
    d.kill(); return f'own file kept as {holders}, the server\'s as {others}'
BIG = '/bench/src/big/big.bin'
def killed_in_a_large_file():
    d = Device('killbig'); d.pair('/big'); target = f'{d.files}/big.bin'; seen = []
    def temp_size(): return sum(os.path.getsize(f'{d.files}/{k}') for k in temps(d.files))
    for goal in (300 << 20, 700 << 20):
        until('part of the file arrives', lambda: temp_size() >= goal); d.kill()
        assert not os.path.exists(target), 'the kill came too late, or an unfinished file has the real name'
        seen.append(temp_size() >> 20); d.start()
    until('the file arrives', lambda: os.path.exists(target)); time.sleep(2)
    assert same(target, BIG), 'content differs'
    assert not temps(d.files), temps(d.files)
    d.kill(); return f'killed with {seen} MiB written; the file is right in the end, no temp file left'
check('a 1 GiB download survives two kills', killed_in_a_large_file)
print(f'SMOKE {passed}/{passed+failed} steps passed'); sys.exit(failed > 0)
