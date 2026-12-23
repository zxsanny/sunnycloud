"""Runs inside the client container: test data, SunnyCloud sign-in and daemon control, checks."""
import hashlib, http.cookiejar, json, os, random, socket, sys, time, urllib.request, urllib.error, urllib.parse
def gen(n, gib):
    r = random.Random(42)
    if not os.path.exists('/data/src/ok'):
        for i in range(n):
            d = f'/data/src/small/d{i%100:02d}'; os.makedirs(d, exist_ok=True)
            open(f'{d}/f{i:05d}.bin','wb').write(os.urandom(int(1024*1024**r.random())))
        for name in ('big','big2'):
            os.makedirs(f'/data/src/{name}', exist_ok=True)
            with open(f'/data/src/{name}/{name}.bin','wb') as f:
                for _ in range(int(gib*1024)): f.write(os.urandom(1<<20))
        open('/data/src/ok','w').write('ok')
    for name in ('small','big','big2'): print(name, *scan(f'/data/src/{name}'))
def scan(d):
    n = s = 0
    for root, dirs, fs in os.walk(d):
        dirs[:] = [x for x in dirs if not x.startswith('.')]
        for f in fs:
            if f.startswith('.') or f.endswith(('.part','.tmp')) or '.~' in f: continue
            try: s += os.path.getsize(f'{root}/{f}'); n += 1
            except FileNotFoundError: pass
    return n, s
def wait(d, n, s, limit):
    end = time.time()+limit
    while time.time() < end:
        if scan(d) == (n, s): print('ok'); return
        time.sleep(.05)
    print('timeout', *scan(d)); sys.exit(1)
def digest(d):
    h = hashlib.sha256()
    for root, dirs, fs in sorted(os.walk(d)):
        dirs[:] = sorted(x for x in dirs if not x.startswith('.'))
        for f in sorted(fs):
            if f.startswith('.'): continue
            h.update(os.path.relpath(f'{root}/{f}', d).encode()); 
            with open(f'{root}/{f}','rb') as fh:
                h.update(hashlib.file_digest(fh,'sha256').digest())
    print(h.hexdigest())
def edit(path, seed):
    with open(path,'r+b') as f: f.seek(os.path.getsize(path)//2+12345); f.write(random.Random(int(seed)).randbytes(1<<20))
class NoRedir(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*a,**k): return None
B = 'https://sunny.bench.test'
JAR = http.cookiejar.MozillaCookieJar('/data/cookies')
def req(url, method='GET', body=None):
    op = urllib.request.build_opener(NoRedir, urllib.request.HTTPCookieProcessor(JAR))
    q = urllib.request.Request(url, method=method, data=json.dumps(body).encode() if body is not None else None, headers={'Content-Type':'application/json','Origin':B})
    try: a = op.open(q, timeout=20)
    except urllib.error.HTTPError as e: a = e
    t = a.read().decode(); JAR.save(ignore_discard=True, ignore_expires=True)
    return a.status, a.headers, t
def signin(setup):
    JAR.clear()
    st,_,t = req(B+'/api/v1/auth/login-attempts','POST',{'provider':'oidc','return_to':'/','client_kind':'web',**({'setup_token':setup} if setup else {})})
    assert st==201,(st,t); u=json.loads(t)['authorization_url']
    st,h,t = req(u+'&login_hint=alice'); assert st==302,(st,t)
    st,h,t = req(h['Location']); assert st==302,(st,t)
    st,_,t = req(B+'/api/v1/accounts/me'); assert st==200,(st,t); print('signed in')
def rpc(home, method, params=None):
    s = socket.socket(socket.AF_UNIX); s.settimeout(30); s.connect(f'{home}/run/sunnycloud/daemon.sock')
    s.sendall((json.dumps({'jsonrpc':'2.0','id':1,'method':method,'params':params or {}})+'\n').encode())
    buf=b''
    while True:
        buf += s.recv(65536)
        while b'\n' in buf:
            line,buf = buf.split(b'\n',1); m=json.loads(line)
            if m.get('id')==1:
                if 'error' in m: raise SystemExit(f'{method}: {m["error"]}')
                return m.get('result')
def login(home):
    for _ in range(100):
        if os.path.exists(f'{home}/run/sunnycloud/daemon.sock'): break
        time.sleep(.1)
    JAR.load(ignore_discard=True, ignore_expires=True)
    rpc(home,'set_server',{'url':B})
    p = rpc(home,'login_start',{'device_name':'bench'})
    st,_,t = req(B+'/api/v1/device-grants?user_code='+urllib.parse.quote(p['user_code'])); assert st==200,(st,t)
    st,_,t = req(B+'/api/v1/device-grants/'+json.loads(t)['grant_id'],'PATCH',{'decision':'approve'}); assert st in(200,204),(st,t)
    for _ in range(100):
        if rpc(home,'login_status')=='Approved': print('approved'); return
        time.sleep(.3)
    raise SystemExit('not approved')
def pair(home, local, server):
    print(rpc(home,'add_pair',{'target':{'Path':{'server_path':server,'create_if_missing':True}},'local_root':local,'rules_text':''}))
if __name__ == '__main__':
    a = sys.argv[2:]
    {'gen':lambda:gen(int(a[0]),float(a[1])),'wait':lambda:wait(a[0],int(a[1]),int(a[2]),float(a[3])),'digest':lambda:digest(a[0]),
     'edit':lambda:edit(*a),'signin':lambda:signin(a[0]),'login':lambda:login(a[0]),'pair':lambda:pair(*a),
     'rpc':lambda:print(json.dumps(rpc(a[0],a[1],json.loads(a[2]) if len(a)>2 else None))),'scan':lambda:print(*scan(a[0]))}[sys.argv[1]]()
