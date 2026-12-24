import sys,time,subprocess,random,io,unicodedata
sys.path.insert(0,'/root/w/rx')
import numpy as np
from PIL import Image,ImageDraw,ImageFont,ImageFilter
from rapidfuzz.distance import Levenshtein as L
VI="""Quang hợp là quá trình thực vật chuyển hóa năng lượng ánh sáng thành năng lượng hóa học, dự trữ trong các hợp chất hữu cơ. Lục lạp chứa sắc tố diệp lục hấp thụ mạnh ánh sáng đỏ và xanh tím. Ở pha sáng, nước bị phân li, giải phóng khí ôxi và tạo ra những phân tử giàu năng lượng. Pha tối cố định khí cacbonic để tổng hợp đường. Người học thường nhầm lẫn giữa hô hấp tế bào với quang hợp, vì cả hai đều liên quan đến chuỗi truyền điện tử. Hãy thử diễn giải lại khái niệm bằng lời của chính mình trước khi đọc tiếp. Những bằng chứng nghiên cứu cho thấy việc tự giải thích giúp ghi nhớ bền vững hơn so với đọc lại nhiều lần. Kỹ thuật ngắt quãng cũng được khuyến nghị rộng rãi ở mọi bậc học. Độ ẩm, nhiệt độ, cường độ chiếu sáng đều ảnh hưởng rõ rệt đến tốc độ phản ứng. Trường đại học tổ chức kỳ thi vào mỗi học kỳ nhằm đánh giá năng lực của sinh viên."""
EN="""Gradient descent updates the parameters of a model in the direction opposite to the gradient of the loss function. The learning rate controls the size of each step; a value that is too large may cause divergence. Stochastic variants estimate the gradient from a small batch of examples, which reduces the cost of each iteration. Momentum accumulates an exponentially decaying average of past gradients. In practice, adaptive methods such as Adam often converge faster, although they may generalize worse than well tuned stochastic gradient descent."""
def page(t,fp,sz=34):
    im=Image.new('L',(1654,2339),255);d=ImageDraw.Draw(im);f=ImageFont.truetype(fp,sz);y=150;ln='';
    for w in (t+' '+t).split():
        if d.textlength(ln+' '+w,font=f)>1330: d.text((160,y),ln,font=f,fill=20);y+=int(sz*1.55);ln=w
        else: ln=(ln+' '+w).strip()
    d.text((160,y),ln,font=f,fill=20);return im
def degr(im,k):
    if k==0:return im
    r=np.random.default_rng(1);im=im.rotate(0.6*k,fillcolor=250,resample=3).filter(ImageFilter.GaussianBlur(0.7*k))
    a=np.asarray(im).astype(np.int16)+r.normal(0,10*k,(im.height,im.width)).astype(np.int16)
    im=Image.fromarray(np.clip(a,0,255).astype(np.uint8)); b=io.BytesIO();im.save(b,'JPEG',quality=60);im=Image.open(b).convert('L')
    if k==2: im=im.resize((im.width//2,im.height//2)).resize((im.width,im.height))
    return im
n=lambda s:' '.join(unicodedata.normalize('NFC',s).split())
strip=lambda s:''.join(c for c in unicodedata.normalize('NFD',s.replace('đ','d').replace('Đ','D')) if not unicodedata.combining(c))
from rapidocr import RapidOCR
eng=RapidOCR(params={'Global.log_level':'error'})
import glob
fonts=[p for p in glob.glob('/usr/share/fonts/truetype/**/*',recursive=True) if p.endswith(('NotoSerif-Regular.ttf','DejaVuSans.ttf'))]
print(fonts)
for lang,t in(('vie',VI),('eng',EN)):
  for fp in fonts:
    for k in(0,1,2):
      im=degr(page(t,fp),k);p='/tmp/p.png';im.save(p,dpi=(200,200));ref=n(t+' '+t)
      s=time.time();o=subprocess.run(['tesseract',p,'-','-l',lang if lang=='eng' else 'vie+eng','--psm','3'],capture_output=True,text=True,env={'OMP_THREAD_LIMIT':'1','PATH':'/usr/bin'}).stdout;tt=time.time()-s
      s=time.time();r=eng(np.asarray(im.convert('RGB')));tr=time.time()-s
      ro=n(' '.join(r.txts or []));o=n(o)
      c=lambda x:100*L.distance(x,ref)/len(ref); cs=lambda x:100*L.distance(strip(x),strip(ref))/len(ref)
      print(f"{lang} {fp.split('/')[-1][:10]} noise{k} | tess CER {c(o):.2f}% nodiac {cs(o):.2f}% {tt:.1f}s | v6small CER {c(ro):.2f}% nodiac {cs(ro):.2f}% {tr:.1f}s",flush=True)
      if k==0 and fp==fonts[0]: print('  v6:',ro[:160])
