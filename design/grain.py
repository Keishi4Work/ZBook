"""Vân gỗ của theme Gỗ, sinh bằng toán nên không dùng ảnh của ai. Chạy: `python3 design/grain.py` (cần numpy, pillow).

Ảnh xám kèm độ trong suốt, phủ lên `bg-chrome`. Độ đậm giữ thấp để chữ vẫn đạt tương phản.
"""
import os
import numpy as np
from PIL import Image

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'assets', 'grain')
STRONGEST = 44  # alpha trên 255


def smooth(rng, n, knots):
    """Đường ngẫu nhiên mượt, từ -1 đến 1."""
    k = rng.uniform(-1, 1, knots + 3)
    x = np.linspace(0, knots, n, endpoint=False)
    i, f = x.astype(int), x % 1
    f = f * f * (3 - 2 * f)
    return k[i] * (1 - f) + k[i + 1] * f


def plank(across, along, seed, heart=0.60, at=0.80, tall=0.40):
    """Tấm ván xẻ dọc thân cây: mặt cắt lệch tâm làm vòng năm thành các hình vòm dài quanh `heart`."""
    rng = np.random.default_rng(seed)
    x = np.arange(across)[:, None] / 400
    y = np.arange(along)[None, :] / along
    sway = 0.035 * smooth(rng, along, 3)[None, :] + 0.012 * smooth(rng, along, 9)[None, :]
    deep = tall * (y - at) + 0.02 * smooth(rng, along, 5)[None, :]
    u = np.sqrt((x + sway - heart) ** 2 + deep ** 2)
    # Vòng năm thưa dày không đều
    rings = 21 * u + 1.1 * np.sin(9 * u + 0.7) + 0.5 * np.sin(23 * u)
    late = (rings % 1) ** 4              # gỗ muộn: đậm dần rồi ngắt
    fibre = (np.repeat(rng.random((across, 1)), along, 1) - 0.5) * 0.30
    tone = late * 0.95 + fibre - 0.12
    grey = np.where(tone > 0, 0, 255).astype(np.uint8)
    alpha = np.where(tone > 0, tone * STRONGEST, -tone * STRONGEST * 0.45)
    return np.dstack([grey, np.round(np.clip(alpha, 0, 255)).astype(np.uint8)])


if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    down = plank(400, 640, 7).transpose(1, 0, 2)
    Image.fromarray(down, 'LA').save(os.path.join(OUT, 'down.png'), optimize=True)
    across = plank(400, 1200, 11, heart=0.30, at=0.72, tall=0.25)[96:132]
    Image.fromarray(across, 'LA').save(os.path.join(OUT, 'across.png'), optimize=True)
