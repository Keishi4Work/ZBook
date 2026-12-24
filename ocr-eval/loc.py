from bench import *
import numpy as np
r=[json.loads(l) for l in open('res.jsonl') if '"pvl_spot"' in l and 'vi_1_0' in l][-1]['out']
P=[(t.strip(),[int(x) for x in re.findall(r'LOC_(\d+)',l)]) for t,l in re.findall(r'([^<\n]+)((?:<\|LOC_\d+\|>){8})',r)]
o=subprocess.run(['tesseract','data/p/vi_1_0.png','-','-l','vie+eng','--psm','3','tsv'],capture_output=True,text=True,env={'OMP_THREAD_LIMIT':'1','PATH':'/usr/bin'}).stdout
T={}
for q in o.splitlines()[1:]:
    f=q.split('\t')
    if f[0]=='5' and f[11].strip():
        x,y,w,h=map(int,f[6:10]);k=tuple(f[1:5]);a=T.get(k,['',9e9,9e9,0,0]);T[k]=[a[0]+' '+f[11],min(a[1],x),min(a[2],y),max(a[3],x+w),max(a[4],y+h)]
m=[]
for t,l in P:
    b=max(T.values(),key=lambda v:-L.distance(v[0].strip(),t))
    if L.distance(b[0].strip(),t)<6: m.append((l[0],l[2],l[1],l[5],1000*b[1]/1654,1000*b[3]/1654,1000*b[2]/2339,1000*b[4]/2339))
m=np.array(m);print(len(P),len(m));np.set_printoptions(precision=0,suppress=True);print(m[:8])
x=np.r_[m[:,0],m[:,1]];X=np.r_[m[:,4],m[:,5]];A=np.polyfit(x,X,1);print('x fit',A,'resid',np.abs(np.polyval(A,x)-X).max())
y=np.r_[m[:,2],m[:,3]];Y=np.r_[m[:,6],m[:,7]];A=np.polyfit(y,Y,1);print('y fit',A,'resid',np.abs(np.polyval(A,y)-Y).max())
