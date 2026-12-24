import re,io,json,random,os
import numpy as np, fitz, pyarrow.parquet as pq
from PIL import Image,ImageDraw,ImageFont,ImageFilter
random.seed(3); os.makedirs('data/p',exist_ok=True); items=[]
W,H=1654,2339
def clean(md):
    out=[]
    for l in open(md):
        l=l.strip()
        if len(l)<120 or l[0] in '|#`<!': continue
        l=re.sub(r'\[([^\]]*)\]\([^)]*\)',r'\1',l); l=re.sub(r'[*`_>]|https?://\S+','',l); l=re.sub(r'^[-\d.]+\s*','',l); out.append(l)
    return out
def render(paras,fp,sz):
    im=Image.new('L',(W,H),255);d=ImageDraw.Draw(im);f=ImageFont.truetype(fp,sz);y=170;used=[]
    for p in paras:
        lines=[];ln=''
        for w in p.split():
            if d.textlength(ln+' '+w,font=f)>1290: lines.append(ln);ln=w
            else: ln=(ln+' '+w).strip()
        lines.append(ln)
        if y+len(lines)*sz*1.5>H-170: break
        for l in lines: d.text((180,y),l,font=f,fill=25);y+=int(sz*1.5)
        y+=int(sz*.5);used.append(p)
    return im,'\n'.join(used),len(used)
def degr(im,k,seed):
    if k==0:return im
    r=np.random.default_rng(seed)
    im=im.rotate([0,.5,-.9][k],fillcolor=248,resample=Image.BICUBIC)
    if k==2: im=im.resize((W*3//5,H*3//5),Image.BILINEAR).resize((W,H),Image.BICUBIC)   # ~120 dpi scan
    im=im.filter(ImageFilter.GaussianBlur(.6*k)); a=np.asarray(im).astype(np.int16)
    sh=np.linspace(0,18*k,W).astype(np.int16)                       # gutter shadow
    a=a-sh[None,:]
    if k==2:
        back=np.asarray(im.transpose(Image.FLIP_LEFT_RIGHT)).astype(np.int16); a=a-((255-back)//9) # bleed-through
        a=np.where(a<120,a+45,a)                                    # faded ink
    a=np.clip(a+r.normal(0,8*k,a.shape),0,255).astype(np.uint8)
    b=io.BytesIO();Image.fromarray(a).save(b,'JPEG',quality=[0,65,45][k]);return Image.open(b).convert('L')
def add(im,txt,**k):
    n=f"{k['set']}_{k['id']}_{k['noise']}"; im.save(f'data/p/{n}.png',dpi=(200,200)); items.append(dict(name=n,text=txt,**k))
D='docs/'; ps=clean(D+'01-pedagogy.md')+clean(D+'02-ux-research.md'); random.shuffle(ps); print(len(ps))
F=['/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf','/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf','/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf']
i=0
for j,fp in enumerate(F):
    im,t,n=render(ps[i:],fp,[31,34,28][j]); i+=n
    for k in(0,1,2): add(degr(im,k,j),t,set='vi',id=j,noise=k)
doc=fitz.open('pvl18.pdf'); c=0
for pn in range(3,40):
    pg=doc[pn]; t=pg.get_text()
    if len(pg.get_images()) or len(pg.get_drawings())>3 or not 2300<len(t)<5000: continue
    px=pg.get_pixmap(matrix=fitz.Matrix(200/72,200/72),colorspace=fitz.csGRAY); im=Image.frombytes('L',(px.width,px.height),px.samples).resize((W,H))
    for k in(0,1,2): add(degr(im,k,10+c),t,set='en',id=c,noise=k)
    c+=1
    if c==2: break
t=pq.read_table('data/news.parquet').to_pylist()
for j,r in enumerate(t[::4]):
    im=Image.open(io.BytesIO(r['image']['bytes'])).convert('L'); print(r['newspaper'],r['year'],im.size,len(r['text']))
    add(im,r['text'],set='news',id=j,noise=9)
json.dump(items,open('data/items.json','w'),ensure_ascii=False); print([x['name'] for x in items])
