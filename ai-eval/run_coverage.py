src=open('/tmp/eval/t4.py').read(); src=src[:src.index('for a in sys.argv[3:]:')]; exec(src)
AP="Liệt kê các ý chính của đoạn gốc mà người đọc cần nắm, 2 đến 4 ý, không trùng nhau. source: số câu gốc. idea: một câu ngắn, đủ nghĩa khi đứng riêng."
def pts(p):
    e=en(*[f"s{k+1}" for k in range(len(sp(P[p])))]); o,t,n,s=call(p,AP,obj({"points":{"type":"array","minItems":2,"maxItems":4,"items":obj({"source":e,"idea":{"type":"string","maxLength":200}})}}),350); out(m="A",i=p,p=p,o=o,raw=None if o else t,n=n,s=s); return [x["idea"] for x in o["points"]] if o else []
CQ="Lời của người học đã được đánh số:\n%s\nCác ý chính của đoạn gốc:\n%s\nVới từng ý chính: covered_by là câu của người học có nói tới ý đó, hoặc none; status: co nếu người học đã nói ý đó, kể cả bằng cách nói khác; thieu nếu không câu nào nói tới; khong_chac nếu không quyết được."
K={}
for p in "ABCDEF": K[p]=pts(p)
for i in [2,0,7,5,12,10,18,15,28,33]:
    p,k,x=I[i]; h=sp(x); kp=K[p]
    if not kp: continue
    sc=obj({f"k{j+1}":obj({"covered_by":en("none",*[f"h{q+1}" for q in range(len(h))]),"status":en("co","thieu","khong_chac")}) for j in range(len(kp))})
    o,t,n,s=call(p,CQ%("\n".join(f"h{j+1}: {z}" for j,z in enumerate(h)),"\n".join(f"k{j+1}: {z}" for j,z in enumerate(kp))),sc,200); out(m="C",i=i,p=p,kind=k,h=h,points=kp,o=o,raw=None if o else t,n=n,s=s)
