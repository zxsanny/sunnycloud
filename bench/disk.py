import os, statistics as s, time
p='/bench/fsync.tmp'; t=[]
for i in range(300):
    f=os.open(p,os.O_CREAT|os.O_WRONLY|os.O_EXCL); os.write(f,os.urandom(100_000)); a=time.perf_counter(); os.fsync(f); t.append((time.perf_counter()-a)*1e3); os.close(f); os.unlink(p)
t.sort(); print(f'fsync of a new 100 kB file: median {s.median(t):.2f} ms, p95 {t[285]:.2f} ms')
