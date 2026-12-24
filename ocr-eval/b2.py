from bench import *
import numpy as np,sys
from PIL import Image
from rapidocr import RapidOCR
def mk(p):
    e=RapidOCR(params={'Global.log_level':'error','EngineConfig.onnxruntime.intra_op_num_threads':2,**p})
    def f(x):
        r=e(np.asarray(Image.open(x).convert('RGB'))); return '\n'.join(r.txts or [])
    return f
sel='vi_1|vi_2_2|en_1|news_[024]'
if sys.argv[1]=='def': run('ppv6s',mk({}),sel)
else: run('ppv6m_vi',mk({'Rec.model_path':'m/pvi/rec.onnx','Rec.rec_keys_path':'m/pvi/ppocr_keys.txt'}),sel)
