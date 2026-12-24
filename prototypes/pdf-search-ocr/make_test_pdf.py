import sys
from reportlab.pdfgen import canvas
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
import re,random
src=open('/tmp/ocrb.py').read(); VI=re.search(r'VI="""(.*?)"""',src,re.S)[1]; EN=re.search(r'EN="""(.*?)"""',src,re.S)[1]
pdfmetrics.registerFont(TTFont('N','/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf'))
W=(VI+' '+EN).split();random.seed(1);c=canvas.Canvas('/root/w/proto/t.pdf')
for p in range(300):
    c.setFont('N',11)
    for l in range(40): c.drawString(50,790-l*18,' '.join(random.choices(W,k=11)))
    c.setFont('N',11);c.drawString(50,60,f'Trang {p}: đường đi của quang hợp số {p}');c.showPage()
c.save();open('/root/w/proto/words.txt','w').write('\n'.join(W))
