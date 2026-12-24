import re,unicodedata,glob,random
random.seed(7)
ONS="ngh|ng|nh|gh|gi|kh|ph|th|tr|ch|qu|b|c|d|đ|g|h|k|l|m|n|p|r|s|t|v|x|"
COD="ng|nh|ch|c|m|n|p|t|"
T={'\u0301':'s','\u0300':'f','\u0309':'r','\u0303':'x','\u0323':'j'}
def split(w):
    d=unicodedata.normalize('NFD',w);tone='';o=''
    for c in d:
        if c in T:tone+=T[c]
        else:o+=c
    return unicodedata.normalize('NFC',o),tone
V="(?:oai|oay|uây|uôi|uya|uyê|uyu|ươi|ươu|iêu|yêu|oeo|oao|ai|ao|au|ay|âu|ây|eo|êu|ia|iê|iu|oa|oă|oe|oi|ôi|ơi|ua|uâ|uê|ui|uô|uơ|uy|ưa|ưi|ươ|ưu|yê|[aăâeêioôơuưy])"
S=re.compile(f"^({ONS})({V})({COD})$",re.I)
M={'ă':'aw','â':'aa','ê':'ee','ô':'oo','ơ':'ow','ư':'uw','đ':'dd'}
M.update({k.upper():v[0].upper()+v[1] for k,v in M.items()})
def enc(w):
    b,t=split(w)
    if not S.match(b) or len(t)>1: return None
    b=b.replace('ươ','uow') if 'ươ' in b else b
    return ''.join(M.get(c,c) for c in b)+t
txt=' '.join(open(f).read() for f in glob.glob('/mnt/project-files/docs/0[1-7]*.md'))
sents=[]
for para in re.split(r'[\n|.:;()`*"“”\[\]]',txt):
    ws=re.findall(r'[^\W\d_]+,?',para)
    ws=[w for w in ws if enc(w.rstrip(','))]
    if len(ws)>=8: sents.append(' '.join(ws[:12]))
sents=list(dict.fromkeys(sents));random.shuffle(sents);sents=sents[:200]
open('want.txt','w').write('\n'.join(sents)+'\n')
open('keys.txt','w').write('\n'.join(' '.join(enc(w.rstrip(','))+(',' if w.endswith(',') else '') for w in s.split()) for s in sents)+'\n')
print(len(sents));print(sents[0]);print(open('keys.txt').readline())
