import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *
GT, KV, BT = 'Giáo trình Xác suất', 'Kỳ vọng có điều kiện', 'Bài tập có lời giải'
def two(paper, w=(55, 45), zoom=1, side=True, focus=1, extra=''):
    return app(sidebar(KV if focus else GT, (GT,)) if side else '', [
        pane(tab(GT, active=True) + tab(BT, preview=True), well(paper_expectation(paper, zoom=zoom)), pdf_status(zoom=round(zoom*100)), focused=not focus, flex=w[0]),
        pane(tab(KV, 'note', True), note_expectation(), note_status(), focused=bool(focus), flex=w[1])], extra)
write('frame/TwoPane', 'PDF cạnh ghi chú, sáng', 1440, 900, two('original'))
write('frame/TwoPaneDark', 'PDF cạnh ghi chú, tối, trang tối', 1440, 900, two('dark'), theme='dark')
write('frame/OnePane', 'Một pane', 1440, 900, app(sidebar(GT, (GT,)), [pane(tab(GT, active=True) + tab('Bài giảng tuần 5') + tab(BT, preview=True), well(paper_expectation(zoom=1.25)), pdf_status(zoom=125), True)]))
back = f'<div style="position:absolute;right:20px;bottom:42px;z-index:4"><button class="z-btn z-float" style="border-radius:14px">{icon("arrow-left",14)}Quay lại tr. 142<span class="ter" style="font-weight:400;font-size:11px">Alt ←</span></button></div>'
write('frame/TwoPdf', 'Hai PDF cạnh nhau, chip Quay lại sau khi nhảy', 1440, 900, app(sidebar(BT, (GT,)), [
    pane(tab(GT, active=True), well(paper_expectation(zoom=.9)), pdf_status(zoom=90)),
    pane(tab(BT, active=True) + tab(KV, 'note'), well(paper_exercise(zoom=.9)), pdf_status(23, 156, 90), True, overlay=back)]))
write('frame/Narrow', 'Cửa sổ 1100×700, sidebar 256', 1100, 700, two('original', (50, 50), .64))
write('frame/Min', 'Cửa sổ nhỏ nhất 960×600, sidebar tự ẩn', 960, 600, two('original', (50, 50), .74, side=False))
write('frame/Focus', 'Chế độ tập trung, chỉ còn tài liệu', 1440, 900, f'<div class="z-win"><div class="z-body"><main class="z-panes">{pane("", well(paper_expectation(zoom=1.12)), "", flex=55).replace("<div class=" + chr(34) + "z-tabs" + chr(34) + "></div>", "")}{divider()}{pane("", note_expectation(), "", True, flex=45).replace("<div class=" + chr(34) + "z-tabs" + chr(34) + "></div>", "")}</main></div></div>')

# Kéo thả: 5 bước + trường hợp đã có 2 pane
W, H = 1200, 750
def one(over='', st='is-dragging'):
    return app(sidebar(GT, (GT,), states={KV: st} if st else None), [pane(tab(GT, active=True), well(paper_expectation(zoom=1)), pdf_status(zoom=100), True)], over)
def inpane(h): return f'<div style="position:absolute;left:256px;right:0;top:70px;bottom:26px">{h}</div>'
write('frame/Drag1', '1. Nhấc lên: di quá 4 px, thẻ hiện trong 80 ms', W, H, one(ghost(KV, 'note', 150, 392) + pointer(140, 384)))
write('frame/Drag2', '2. Giữa pane: mở thành tab tại đây', W, H, one(inpane(drop('Mở tại đây')) + ghost(KV, 'note', 640, 300) + pointer(630, 292)))
write('frame/Drag3', '3. Cách mép 25%: khung trượt sang nửa phải, 120 ms', W, H, one(inpane(drop('Mở bên phải', '50%', '50%', 'columns-2')) + ghost(KV, 'note', 1010, 300) + pointer(1000, 292)))
L_, R_ = pane(tab(GT, active=True), well(paper_expectation(zoom=.86)), pdf_status(zoom=86), flex=50), pane(tab(KV, 'note', True), note_expectation(caret=False), note_status(), True, flex=50)
write('frame/Drag4', '4. Thả: pane mở rộng trong 200 ms, nội dung có ngay', W, H, app(sidebar(KV, (GT,)), [
    pane(tab(GT, active=True), well(paper_expectation(zoom=1)), pdf_status(zoom=100), flex=70),
    f'<section class="z-pane is-focused" style="flex:30 1 0;overflow:hidden"><div style="width:472px;height:100%;display:flex;flex-direction:column">{R_.replace("flex:50 1 0;", "flex:1 1 0;")}</div></section>'], split=True))
write('frame/Drag5', '5. Xong: hai pane, pane mới giữ focus', W, H, app(sidebar(KV, (GT,)), [L_, R_]))
write('frame/Drag6', 'Khi đã có hai pane: cả pane là một vùng nhận, không có pane thứ ba', W, H, app(sidebar(GT, (GT,), states={'Bài giảng tuần 5': 'is-dragging'}), [L_, R_],
      f'<div style="position:absolute;left:256px;top:70px;bottom:26px;width:471px">{drop("Mở tại đây")}</div>' + ghost('Bài giảng tuần 5', 'pdf', 470, 300) + pointer(460, 292)))
exec(open(os.path.join(ROOT, 'src', 'prototype.py'), encoding='utf-8').read())
layout('frame', [('Bản chạy thử: bấm Play, kéo file từ sidebar vào mép phải', ['frame/Prototype']), ('Khung chính', ['frame/TwoPane', 'frame/TwoPaneDark', 'frame/OnePane', 'frame/TwoPdf']),
    ('Kéo thả mở tài liệu', ['frame/Drag1', 'frame/Drag2', 'frame/Drag3', 'frame/Drag4', 'frame/Drag5', 'frame/Drag6']), ('Cửa sổ hẹp và chế độ tập trung', ['frame/Narrow', 'frame/Min', 'frame/Focus'])])
