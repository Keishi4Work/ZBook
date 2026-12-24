from bench import *
import difflib
R=[json.loads(l) for l in open('res.jsonl')]
def boxes(p):
    o=subprocess.run(['tesseract',f'data/p/{p}.png','-','-l','vie+eng','--psm','3','--dpi','200','tsv'],capture_output=True,text=True,env={'OMP_THREAD_LIMIT':'1','PATH':'/usr/bin'}).stdout
    return [f for f in (q.split('\t') for q in o.splitlines()[1:]) if f[0]=='5' and f[11].strip()]
for p in('vi_1_2','vi_1_0'):
    v=[r for r in R if r['engine'] in('pvl_spot','pvl_ocr') and r['page']==p][-1]['out']
    a=re.sub(r'<\|LOC_\d+\|>','',v).split(); B=boxes(p); b=[f[11] for f in B]
    A=[re.sub(r'\W','',strip(x)) for x in a]; C=[re.sub(r'\W','',strip(x)) for x in b]
    ex=near=interp=0
    for op,i1,i2,j1,j2 in difflib.SequenceMatcher(None,A,C,autojunk=False).get_opcodes():
        if op=='equal': ex+=i2-i1
        elif op=='replace' and i2-i1==j2-j1: near+=i2-i1
        elif op in('replace','delete'): interp+=i2-i1; print('  ',op,' '.join(a[i1:i2])[:70],'|',' '.join(b[j1:j2])[:50]) if i2-i1>4 else 0
    n=len(a);print(p,'words',n,'exact box',round(100*ex/n,1),'1-1 box',round(100*near/n,1),'needs interpolation',round(100*interp/n,1))
