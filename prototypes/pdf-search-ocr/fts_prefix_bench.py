import sqlite3,time,random,os
random.seed(2);W=[w.lower() for w in open('/root/w/proto/words.txt').read().split()]
import unicodedata
f=lambda s:''.join(c for c in unicodedata.normalize('NFD',s.replace('đ','d')) if not unicodedata.combining(c))
W=[f(w) for w in W]; V=[a+b+c for a in ('b','c','d','du','duo','h','kh','ng','qu','t','th','tr') for b in 'aeiouy' for c in ('','c','i','m','n','ng','nh','p','t','u')]
if os.path.exists('/tmp/p.db'):os.remove('/tmp/p.db')
c=sqlite3.connect('/tmp/p.db');c.execute("pragma synchronous=off")
c.execute("create virtual table f using fts5(fold,content='',prefix='1 2 3',tokenize='unicode61 remove_diacritics 0')")
t=time.time();c.executemany("insert into f(rowid,fold) values(?,?)",((i,' '.join(random.choices(W,k=80)+random.choices(V,k=320))) for i in range(30000)));c.commit();print('build %.1fs'%(time.time()-t),os.path.getsize('/tmp/p.db')//10**6,'MB',len(V),'vocab')
for q in ('d*','du*','duo*','duong*','"quang ho"*'):
  for o in ('','order by rank '):
    v=[]
    for _ in range(7):
        t=time.time();c.execute(f"select rowid from f where f match ? {o}limit 50",(q,)).fetchall();v.append((time.time()-t)*1e3)
    print(q,o or 'no-rank','%.1f ms'%sorted(v)[3])
