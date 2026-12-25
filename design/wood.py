"""Chất gỗ của theme Gỗ, sinh bằng toán nên không dùng ảnh của ai.

Chạy `python3 design/wood.py` (cần numpy, pillow). Ghi `assets/wood/*.webp`, rồi đo: chữ và icon của theme phải
đạt 4,5:1 cả trên chỗ sáng nhất lẫn tối nhất của mỗi tấm.
"""
import json, os
import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), 'assets', 'wood')


def noise(rng, across, along, wide, long):
    """Nhiễu mượt từ -1 đến 1; mỗi đốm rộng `wide` ngang thớ và dài `long` dọc thớ."""
    small = rng.uniform(-1, 1, (max(2, round(across / wide) + 2), max(2, round(along / long) + 2)))
    return np.asarray(Image.fromarray(small.astype(np.float32)).resize((along, across), Image.BICUBIC))


def plank(across, along, seed, heart, at, tall, rings=24.0, calm=1.0):
    """Độ sáng 0 đến 1 của một tấm ván, trục 0 ngang thớ. Tim gỗ ở `heart` (đơn vị 800 px), vòm vòng năm ở `at`;
    `calm` nhỏ thì thớ thẳng."""
    rng = np.random.default_rng(seed)
    x = np.arange(across)[:, None] / 800
    y = np.arange(along)[None, :] / along
    sway = calm * 0.022 * noise(rng, across, along, 700, along / 3) + calm * 0.006 * noise(rng, across, along, 160, along / 10)
    u = np.sqrt((x + sway - heart) ** 2 + (tall * (y - at)) ** 2 + 0.005)
    # Vòng năm thưa dày không đều; mỗi vòng sáng rồi sẫm dần và ngắt
    turn = rings * u + 1.0 * np.sin(8 * u + 0.7) + 0.45 * np.sin(21 * u)
    ring = turn % 1
    late = ring ** 3.2 * np.clip((1 - ring) / 0.05, 0, 1)
    shade = noise(rng, across, along, 260, along / 2)          # mảng đậm nhạt lớn
    silk = noise(rng, across, along, 26, along / 3)            # ánh gỗ
    fibre = noise(rng, across, along, 2.4, 420) * 0.6 + noise(rng, across, along, 1.2, 150) * 0.4
    tone = 0.60 + 0.13 * shade + 0.09 * silk + 0.11 * fibre - 0.42 * late
    # Mạch gỗ: vệt ngắn sẫm, dày hơn ở phần gỗ sớm
    pore = noise(rng, across, along, 1.6, 46)
    tone -= 0.30 * np.clip(pore - 0.52, 0, 1) * (1.2 - ring)
    return np.clip(tone, 0, 1)


def color(tone, dark, light):
    d, l = (np.array([int(c[i:i + 2], 16) for i in (1, 3, 5)], float) for c in (dark, light))
    return d + (l - d) * tone[..., None]


def save(name, rgb):
    Image.fromarray(np.round(np.clip(rgb, 0, 255)).astype(np.uint8)).save(
        os.path.join(OUT, name + '.webp'), quality=88, method=6)


def desk(width, height, dark, light):
    """Mặt bàn ghép từ các tấm ngang, có khe và cạnh vát."""
    rows, y, seed = [], 0, 40
    rng = np.random.default_rng(5)
    while y < height:
        tall = min(height - y, int(rng.integers(230, 330)))
        tone = plank(tall, width, seed, heart=rng.choice([-0.30, -0.18, 0.55, 0.70]), at=rng.uniform(0.1, 0.9),
                     tall=rng.uniform(0.12, 0.30), rings=46, calm=0.6)
        tone = np.clip(tone + rng.uniform(-0.10, 0.10), 0, 1)
        rgb = color(tone, dark, light)
        rgb[:2] *= 0.35                                         # khe
        rgb[2:4] = rgb[2:4] * 1.0 + 9                           # cạnh bắt sáng
        rgb[-3:] *= 0.72
        rows.append(rgb)
        y += tall
        seed += 1
    return np.concatenate(rows)


def luminance(rgb):
    c = np.asarray(rgb, float) / 255
    c = np.where(c <= .04045, c / 12.92, ((c + .055) / 1.055) ** 2.4)
    return c @ [.2126, .7152, .0722]


def check(name, inks):
    im = np.asarray(Image.open(os.path.join(OUT, name + '.webp')).convert('RGB'))
    lum = luminance(im)
    top = np.percentile(lum, 99.9)
    worst = min(((luminance([int(v[i:i + 2], 16) for i in (1, 3, 5)]) + .05) / (top + .05), k) for k, v in inks.items())
    print(f'{name}: trung bình {np.round(im.mean((0, 1))).astype(int)}, kém nhất {worst[1]} {worst[0]:.2f}:1, '
          f'{os.path.getsize(os.path.join(OUT, name + ".webp")) // 1024} KB')
    assert worst[0] >= 4.5, name


if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    # Sidebar: một tấm dựng đứng
    save('panel', color(plank(800, 1800, 7, heart=0.62, at=0.72, tall=0.50), '#1E120A', '#503421').transpose(1, 0, 2))
    # Thanh ngang: tiêu đề, dải tab, thanh dưới, mép kệ
    save('beam', color(plank(800, 2400, 11, heart=0.30, at=0.62, tall=0.55)[330:402], '#20130B', '#533724'))
    # Ván nổi: thẻ project
    save('board', color(plank(400, 1200, 23, heart=0.56, at=0.60, tall=0.55), '#2D1D12', '#5A3D2A'))
    # Mặt bàn sau trang PDF, lưng kệ, nền trang chủ
    save('desk', desk(1920, 1200, '#120A06', '#332115'))
    wood = json.load(open(os.path.join(HERE, 'tokens.json'), encoding='utf-8'))['color']['wood']
    inks = {k: wood[k] for k in ('text-primary', 'text-secondary', 'text-tertiary', 'accent', 'kind-pdf', 'kind-note', 'success', 'warning', 'danger')}
    for name in ('panel', 'beam', 'board', 'desk'):
        check(name, inks)
