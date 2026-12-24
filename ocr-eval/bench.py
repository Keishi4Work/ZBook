import sys,json,time,subprocess,re,unicodedata,base64,urllib.request
from collections import Counter
from rapidfuzz.distance import Levenshtein as L
items=json.load(open('data/items.json'))
nf=lambda s:' '.join(unicodedata.normalize('NFC',re.sub(r'[*#|_]|<[^>]*>','',s)).replace('’',"'").replace('“','"').replace('”','"').replace('ﬁ','fi').replace('ﬂ','fl').split())
strip=lambda s:''.join(c for c in unicodedata.normalize('NFD',s.replace('đ','d').replace('Đ','D')) if not unicodedata.combining(c)).lower()
words=lambda s:re.findall(r'\w+',nf(s).lower())
def score(h,r):
    H,R=nf(h),nf(r); a,b=Counter(words(h)),Counter(words(r)); c=sum((a&b).values())
    fa,fb=Counter(words(strip(h))),Counter(words(strip(r)))
    return dict(cer=round(100*L.distance(H,R)/len(R),2),rec=round(100*c/max(1,sum(b.values())),1),prec=round(100*c/max(1,sum(a.values())),1),fold=round(100*sum((fa&fb).values())/max(1,sum(fb.values())),1))
def tess(p,dpi=200):
    o=subprocess.run(['tesseract',p,'-','-l','vie+eng','--psm','3','--dpi',str(dpi),'tsv'],capture_output=True,text=True,env={'OMP_THREAD_LIMIT':'1','PATH':'/usr/bin'}).stdout
    ln={};conf=[]
    for r in o.splitlines()[1:]:
        f=r.split('\t')
        if f[0]=='5' and f[11].strip(): ln.setdefault(tuple(f[1:5]),[]).append(f[11]);conf.append((float(f[10]),len(f[11])))
    tess.conf=sum(c*n for c,n in conf)/max(1,sum(n for _,n in conf))
    return '\n'.join(' '.join(v) for v in ln.values())
def vlm(prompt,maxt=4096,port=8099,cap=None):
    def f(p):
        d=open(p,'rb').read()
        if cap:
            from PIL import Image; import io
            im=Image.open(p); s=cap/max(im.size); im=im.resize((int(im.width*s),int(im.height*s)),Image.LANCZOS) if s<1 else im; b=io.BytesIO(); im.save(b,'PNG'); d=b.getvalue()
        c=[{'type':'image_url','image_url':{'url':'data:image/png;base64,'+base64.b64encode(d).decode()}}]
        if prompt: c.append({'type':'text','text':prompt})
        q=json.dumps({'messages':[{'role':'user','content':c}],'temperature':0,'max_tokens':maxt,'chat_template_kwargs':{'enable_thinking':False}}).encode()
        r=json.load(urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{port}/v1/chat/completions',q,{'Content-Type':'application/json'}),timeout=580))
        f.t=r.get('timings'); f.fin=r['choices'][0]['finish_reason']; return r['choices'][0]['message']['content']
    return f
def run(name,fn,sel):
    for it in items:
        if not re.search(sel,it['name']): continue
        s=time.time();o=fn(f"data/p/{it['name']}.png");dt=time.time()-s
        rec=dict(engine=name,page=it['name'],s=round(dt,1),**score(o,it['text'])); rec.update({'conf':round(tess.conf)} if name.startswith('tess') else {}); 
        if getattr(fn,'t',None): rec.update(pt=fn.t['prompt_n'],pms=round(fn.t['prompt_ms']),gt=fn.t['predicted_n'],gms=round(fn.t['predicted_ms']),fin=fn.fin)
        print(json.dumps(rec),flush=True); open('res.jsonl','a').write(json.dumps({**rec,'out':o},ensure_ascii=False)+'\n')
