from bench import *
P=vlm('OCR:'); S=vlm('Spotting:'); N=vlm('',port=8098,cap=1540); G=vlm('grounding',port=8098,cap=1540)
for n,f,s in [('pvl_spot',S,'vi_1_0'),('lon3',N,'news_0'),('pvl_ocr',P,'en_1_2'),('pvl_ocr',P,'vi_2_2'),('pvl_ocr',P,'news_4'),('lon3',N,'vi_2_2'),('lon3',N,'en_1_2'),('pvl_ocr',P,'news_2'),('lon3_g',G,'vi_2_2')]:
    try: run(n,f,s)
    except Exception as e: print(n,s,repr(e),flush=True)
