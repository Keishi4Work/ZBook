#!/usr/bin/env python3
"""Sinh các PDF mẫu trong thư mục này. Chạy: python3 make_fixtures.py

Chữ tự viết cho Zbook, không lấy từ tài liệu nào. Font nhúng là DejaVu (giấy phép Bitstream Vera, cho phép
nhúng và phân phối lại). Cần: reportlab, pillow, gói fonts-dejavu.
"""
import io
import random
import sys
import unicodedata
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont
from reportlab.lib.pdfencrypt import StandardEncryption
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics, ttfonts
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen import canvas

OUT = Path(__file__).resolve().parent
FONTS = Path(sys.argv[1] if len(sys.argv) > 1 else "/usr/share/fonts/truetype/dejavu")
SERIF = str(FONTS / "DejaVuSerif.ttf")
A4 = (595.0, 842.0)

pdfmetrics.registerFont(TTFont("Serif", SERIF))
legacy = TTFont("Legacy", SERIF)
legacy.face.name = b".VnTime"
pdfmetrics.registerFont(legacy)

# Bảng mã TCVN3: ký tự Unicode -> ký tự mà lớp chữ của PDF cũ trả về.
TCVN3 = dict(
    zip(
        "àảãáạằẳẵắặầẩẫấậèẻẽéẹềểễếệìỉĩíịòỏõóọồổỗốộờởỡớợùủũúụừửữứựỳỷỹýỵăâêôơưđĂÂÊÔƠƯĐ",
        "µ¶·¸¹»¼½¾ÆÇÈÉÊËÌÎÏÐÑÒÓÔÕÖ×ØÜÝÞßáâãäåæçèéêëìíîïñòóôõö÷øùúûüýþ¨©ª«¬\u00ad®¡¢£¤¥¦§",
    )
)
_cmap = ttfonts.makeToUnicodeCMap


def _legacy_cmap(font_name, subset):
    if ".VnTime" in font_name:
        subset = [ord(TCVN3.get(chr(c), chr(c))) for c in subset]
    return _cmap(font_name, subset)


ttfonts.makeToUnicodeCMap = _legacy_cmap

P1 = [
    "Kỳ vọng có điều kiện là phép chiếu trực giao.",
    "Mỗi biến ngẫu nhiên đều có một phân phối riêng,",
    "và đường hồi quy đi qua điểm trung bình của mẫu.",
    "Người học nên tự diễn đạt lại bằng lời của mình.",
]
P2 = [
    "The learner reads the page once, then closes the book.",
    "A short summary written from memory shows what is miss-",
    "ing, and the next reading becomes easier to follow.",
]
P3 = [
    "Quang hợp biến năng lượng ánh sáng thành hóa năng.",
    "Diệp lục hấp thụ mạnh ánh sáng đỏ và ánh sáng xanh.",
    "Nước được hút từ rễ lên lá qua các mạch gỗ.",
]
SCAN_1 = [
    "Chương hai: Dao động điều hòa",
    "",
    "Con lắc lò xo gồm một vật nặng gắn vào đầu lò xo.",
    "Khi kéo vật ra khỏi vị trí cân bằng rồi thả nhẹ,",
    "vật chuyển động qua lại quanh vị trí cân bằng đó.",
    "Thời gian để vật đi hết một vòng gọi là chu kỳ.",
    "Lực đàn hồi luôn hướng về vị trí cân bằng.",
    "Bỏ qua ma sát thì biên độ không thay đổi.",
]
SCAN_2 = [
    "Bài tập cuối chương",
    "",
    "Một vật nặng hai trăm gam treo vào lò xo nhẹ.",
    "Hãy tính chu kỳ dao động của vật nặng này.",
    "Biên độ ảnh hưởng thế nào tới tốc độ lớn nhất?",
    "Giải thích bằng định luật bảo toàn cơ năng.",
]


def new(name, size=A4, **kw):
    c = canvas.Canvas(str(OUT / name), pagesize=size, invariant=1, pageCompression=1, **kw)
    c.setTitle(name)
    return c


def lines(c, rows, x=72, y=760, size=13, lead=22, font="Serif"):
    c.setFont(font, size)
    for row in rows:
        c.drawString(x, y, row)
        y -= lead


def scan(rows, seed, dpi=200, angle=0.25):
    """Giả lập bản quét: chữ in, hơi nghiêng, mờ nhẹ, có nhiễu."""
    w, h = int(A4[0] / 72 * dpi), int(A4[1] / 72 * dpi)
    im = Image.new("L", (w, h), 250)
    d = ImageDraw.Draw(im)
    body = ImageFont.truetype(SERIF, int(13 / 72 * dpi))
    y = int(1.1 * dpi)
    for row in rows:
        d.text((int(0.9 * dpi), y), row, font=body, fill=25)
        y += int(22 / 72 * dpi)
    im = im.rotate(angle, resample=Image.BICUBIC, fillcolor=250).filter(ImageFilter.GaussianBlur(0.6))
    rng = random.Random(seed)
    noise = Image.frombytes("L", (w // 4, h // 4), rng.randbytes((w // 4) * (h // 4))).resize((w, h))
    im = ImageChops.subtract(im, noise.point(lambda v: v // 20))
    buf = io.BytesIO()
    im.save(buf, "JPEG", quality=35)
    buf.seek(0)
    return ImageReader(buf)


def full_image(c, img):
    c.drawImage(img, 0, 0, *A4)


def main():
    # Có chữ: tiếng Việt, tiếng Anh có gạch nối cuối dòng, trang trắng.
    c = new("chu-viet.pdf")
    for rows in (P1, P2, []):
        lines(c, rows)
        c.showPage()
    c.save()

    c = new("scan.pdf")
    for i, rows in enumerate((SCAN_1, SCAN_2)):
        full_image(c, scan(rows, i))
        c.showPage()
    c.save()

    c = new("tron.pdf")
    lines(c, P1)
    c.showPage()
    full_image(c, scan(SCAN_2, 7))
    c.showPage()
    lines(c, P3)
    c.showPage()
    c.save()

    # Bản quét có lớp chữ tàng hình sai bét, như máy quét cũ nhúng vào.
    c = new("scan-chu-an.pdf")
    full_image(c, scan(SCAN_1, 3))
    t = c.beginText(65, 760)
    t.setFont("Serif", 13)
    t.setTextRenderMode(3)
    t.setLeading(22)
    for row in ("Chvong hoi: Doo dgng dicu hba", "Csn llc lb xq gbm mgt vft nbng", "gzn vho dbu lx xq khj kgo vtt",
                "rx khqj vx trj cbn bzng rgi thz", "Lvc dzn hgi lujn hvgng vg vj trj"):
        t.textLine(row)
    c.drawText(t)
    c.showPage()
    c.save()

    # Bốn góc xoay, CropBox lệch gốc. Nội dung xoay ngược lại nên người đọc thấy chữ thẳng, như trang bảng nằm ngang.
    c = new("xoay.pdf")
    w, h = A4
    for angle, (dx, dy) in {0: (0, 0), 90: (w, 0), 180: (w, h), 270: (0, h)}.items():
        # reportlab tự đổi chỗ hai cạnh của MediaBox khi xoay 90 hoặc 270.
        c.setPageSize(A4 if angle % 180 == 0 else A4[::-1])
        c.setPageRotation(angle)
        c.setCropBox((40, 60, 555, 800))
        c.translate(dx, dy)
        c.rotate(angle)
        lines(c, [f"Trang này xoay {angle} độ", "Chữ vẫn phải nằm đúng chỗ đã vẽ."], x=100, y=450)
        c.showPage()
    # Chữ chạy dọc trên trang không xoay.
    c.setPageSize(A4)
    c.setPageRotation(0)
    c.translate(w, 0)
    c.rotate(90)
    lines(c, ["Bảng này in nằm ngang", "Đọc phải nghiêng đầu"], x=100, y=450)
    c.showPage()
    c.save()

    c = new("mat-khau.pdf", encrypt=StandardEncryption("zbook", ownerPassword="chu", strength=128))
    lines(c, P3)
    c.showPage()
    c.save()

    c = new("muc-luc.pdf")
    outline = [
        ("chuong-1", "Chương 1. Mở đầu", 0, 1, 760),
        ("muc-1-1", "1.1 Biến cố", 1, 1, 500),
        ("muc-1-2", "1.2 Xác suất", 1, 2, 760),
        ("chuong-2", "Chương 2. Kỳ vọng", 0, 3, 421),
    ]
    for page in range(1, 5):
        lines(c, [f"Trang {page} của giáo trình mẫu"])
        for key, title, level, at, y in outline:
            if at == page:
                c.bookmarkPage(key, fit="XYZ", left=0, top=y)
                c.addOutlineEntry(title, key, level)
        c.showPage()
    c.save()

    # Dấu rời (NFD), như PDF xuất từ macOS.
    c = new("nfd.pdf")
    lines(c, [unicodedata.normalize("NFD", s) for s in P1])
    c.showPage()
    c.save()

    # Font TCVN3: nhìn thì đúng, lớp chữ là ký tự rác.
    c = new("vntime.pdf")
    lines(c, P3 + P1, font="Legacy")
    c.showPage()
    c.save()

    rng = random.Random(42)
    (OUT / "hong.pdf").write_bytes(b"%PDF-1.7\n" + rng.randbytes(4096))

    total = sum(p.stat().st_size for p in OUT.glob("*.pdf"))
    for p in sorted(OUT.glob("*.pdf")):
        print(f"{p.stat().st_size:>8} {p.name}")
    assert total < 2_000_000, total


if __name__ == "__main__":
    main()
