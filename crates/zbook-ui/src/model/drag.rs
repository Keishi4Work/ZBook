//! Kéo thả trong app. Không dùng `on_drag` của GPUI: ngưỡng của nó cố định 2 px, và mỗi lần chuột di nó vẽ lại cả
//! cửa sổ, bỏ qua view đã cache. Ở đây chỉ `DragLayer` vẽ lại (07 mục 10.2).

use super::tree::{Row, Spot};
use crate::service::{Entry, ItemId};
use crate::theme::metrics;
use crate::theme::tokens::{motion, size};
use gpui::{
    Bounds, Context, EntityId, EventEmitter, Pixels, Point, ScrollHandle, SharedString, point, px,
    size as area,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use zbook_core::anchor::TextPos;
use zbook_core::workspace::{Side, TabId, TabKind, Target};
use zbook_core::{DocId, FolderId, NoteId};

/// Thứ đang được kéo.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Các dòng của sidebar, dòng đang giữ chuột đứng đầu.
    Rows(Vec<Entry>),
    Tab {
        pane: usize,
        id: TabId,
        kind: TabKind,
    },
    /// File PDF kéo từ hệ điều hành.
    Files(Vec<PathBuf>),
    /// Đoạn đang chọn trong PDF, để trích vào ghi chú.
    Passage {
        doc: DocId,
        span: (TextPos, TextPos),
    },
}

impl Source {
    pub fn kind(&self) -> Option<TabKind> {
        match self {
            Self::Rows(_) => self.item().map(TabKind::from),
            Self::Tab { kind, .. } => Some(*kind),
            Self::Files(_) | Self::Passage { .. } => None,
        }
    }

    /// File duy nhất đang kéo từ sidebar: chỉ khi đó mới mở được vào pane.
    pub fn item(&self) -> Option<ItemId> {
        match self {
            Self::Rows(rows) => match rows[..] {
                [Entry::Item(item)] => Some(item),
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// Xếp vào chỗ này của cây.
    Place(Spot),
    /// Gom các dòng đang kéo vào một thư mục mới.
    Group,
    /// Mở pane mới ở bên này.
    Edge(Side),
    Pane(usize),
    /// Trong dải tab, trước tab `index`.
    Strip {
        pane: usize,
        index: usize,
    },
    /// Chỉ thêm vào project, trong thư mục này nếu có.
    Add(Option<FolderId>),
    /// Chưa có project: tạo mới từ các file này.
    Create,
    /// Trích vào giữa hai khối của ghi chú, ở byte `at`.
    Quote {
        note: NoteId,
        at: usize,
    },
}

impl Drop {
    /// Chỗ mở tương ứng trong workspace.
    pub fn target(self) -> Option<Target> {
        match self {
            Self::Edge(side) => Some(Target::Side(side)),
            Self::Pane(index) => Some(Target::Pane { index, at: None }),
            Self::Strip { pane, index } => Some(Target::Pane {
                index: pane,
                at: Some(index),
            }),
            Self::Place(_) | Self::Group | Self::Add(_) | Self::Create | Self::Quote { .. } => None,
        }
    }
}

/// Vị trí thật của các vùng nhận, do từng view ghi lại khi vẽ. Lớp kéo đọc từ đây nên không cần ai vẽ lại.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub sidebar: Option<Bounds<Pixels>>,
    pub list: ListArea,
    /// View của sidebar, để vẽ lại khi lớp kéo cuộn danh sách của nó.
    pub side_view: Option<EntityId>,
    /// Vùng bên phải sidebar.
    pub main: Option<Bounds<Pixels>>,
    pub panes: Vec<PaneArea>,
    pub has_project: bool,
    /// Trang tổng quan đang che các pane.
    pub home: bool,
    /// Ghi chú đang hiện, chỉ có trong lúc kéo một đoạn PDF.
    pub note: Option<NoteArea>,
    /// Lớp kéo: vẽ lại khi các khe của ghi chú xê dịch mà con trỏ đứng yên.
    pub layer: Option<EntityId>,
}

#[derive(Clone, Debug)]
pub struct NoteArea {
    pub note: NoteId,
    /// View để vẽ lại khi cuộn.
    pub view: EntityId,
    pub scroll: ScrollHandle,
    pub left: Pixels,
    pub width: Pixels,
    /// Các khe giữa hai khối: tung độ của vạch, và chỗ chèn (byte).
    pub gaps: Vec<(Pixels, usize)>,
}

impl NoteArea {
    /// Vạch của cùng ghi chú đó, ở cùng chỗ.
    pub fn agrees(&self, other: &Self) -> bool {
        let same = |((y, at), (other_y, other_at)): (&(Pixels, usize), &(Pixels, usize))| {
            at == other_at && (*y - *other_y).abs() < px(0.5)
        };
        self.note == other.note
            && self.gaps.len() == other.gaps.len()
            && self.gaps.iter().zip(&other.gaps).all(same)
    }

    fn sees(&self, y: Pixels) -> bool {
        let view = self.scroll.bounds();
        y >= view.top() && y <= view.bottom()
    }

    /// Khe gần con trỏ nhất trong những khe đang thấy.
    fn gap_near(&self, at: Point<Pixels>) -> Option<usize> {
        if !self.scroll.bounds().contains(&at) {
            return None;
        }
        let far = |y: Pixels| f32::from((y - at.y).abs());
        (self.gaps.iter())
            .filter(|(y, _)| self.sees(*y))
            .min_by(|a, b| far(a.0).total_cmp(&far(b.0)))
            .map(|(_, gap)| *gap)
    }

    /// Mỗi giây cuộn bao nhiêu pixel khi con trỏ sát mép trên (âm) hoặc mép dưới, kể cả khi đã vượt mép.
    pub fn pull(&self, at: Point<Pixels>) -> f32 {
        pull(self.scroll.bounds(), at)
    }

    /// Cuộn thêm `by`. `false`: đã hết chỗ cuộn.
    pub fn roll(&mut self, by: Pixels) -> bool {
        // Khung hình kế tiếp mới ghi lại các khe: dời trước để vạch đi cùng chữ
        let moved = roll(&self.scroll, by);
        for (gap, _) in &mut self.gaps {
            *gap += moved;
        }
        moved != px(0.)
    }
}

fn pull(view: Bounds<Pixels>, at: Point<Pixels>) -> f32 {
    if at.x < view.left() || at.x > view.right() {
        return 0.0;
    }
    let edge = metrics::DRAG_EDGE.min(f32::from(view.size.height) / 4.0);
    let deep = |inside: Pixels| (edge - f32::from(inside)).clamp(0.0, edge) / edge;
    (deep(view.bottom() - at.y) - deep(at.y - view.top())) * metrics::DRAG_EDGE_SPEED
}

/// Cuộn thêm `by`, trả về nội dung đã dời bao nhiêu.
fn roll(scroll: &ScrollHandle, by: Pixels) -> Pixels {
    let old = scroll.offset();
    let y = (old.y - by).clamp(-scroll.max_offset().y, px(0.));
    scroll.set_offset(point(old.x, y));
    y - old.y
}

/// Cây file trong sidebar.
#[derive(Clone, Debug, Default)]
pub struct ListArea {
    /// Hàng nút và bộ lọc ngay trên cây.
    pub head: Option<Bounds<Pixels>>,
    /// Vùng nhìn thấy của danh sách.
    pub view: Option<Bounds<Pixels>>,
    /// Tung độ của hàng đầu tiên, đã trừ phần cuộn.
    pub top: Pixels,
    pub rows: Rc<Vec<Row>>,
    pub scroll: Option<ScrollHandle>,
}

impl ListArea {
    /// Hàng ở tung độ này, và con trỏ đang ở phần nào của hàng, 0 đến 1.
    fn row_at(&self, y: Pixels) -> Option<(Row, f32)> {
        let step = (y - self.top) / px(metrics::ROW_STEP);
        let row = self.rows.get(step.max(0.0) as usize)?;
        Some((*row, step.max(0.0).fract()))
    }

    fn position(&self, entry: Entry) -> Option<usize> {
        self.rows.iter().position(|r| r.entry == entry)
    }

    /// Tung độ mép trên của hàng.
    fn row_top(&self, index: usize) -> Pixels {
        self.top + px(index as f32 * metrics::ROW_STEP)
    }

    /// Các hàng `from..to`, cắt theo phần đang thấy.
    fn block(&self, from: usize, to: usize) -> Option<Bounds<Pixels>> {
        let view = self.view?;
        let top = self.row_top(from).max(view.top());
        let bottom = (self.row_top(to) - px(metrics::HAIRLINE)).min(view.bottom());
        let seen = bottom > top;
        seen.then(|| Bounds::from_corners(point(view.left(), top), point(view.right(), bottom)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct PaneArea {
    pub bounds: Bounds<Pixels>,
    pub tabs: Vec<Bounds<Pixels>>,
}

pub type SharedGeometry = Rc<RefCell<Geometry>>;

impl PaneArea {
    pub fn strip(&self) -> Bounds<Pixels> {
        Bounds::new(
            self.bounds.origin,
            area(self.bounds.size.width, px(size::TABS)),
        )
    }

    /// Vùng nội dung: dưới dải tab, trên thanh dưới.
    pub fn content(&self) -> Bounds<Pixels> {
        let cut = px(size::TABS + size::STATUSBAR);
        Bounds::new(
            self.bounds.origin + point(px(0.), px(size::TABS)),
            area(
                self.bounds.size.width,
                (self.bounds.size.height - cut).max(px(0.)),
            ),
        )
    }
}

impl Geometry {
    /// Đích ở vị trí con trỏ. `alone`: cả app chỉ có đúng một tab và đó là thứ đang kéo.
    pub fn drop_at(&self, at: Point<Pixels>, source: &Source, alone: bool) -> Option<Drop> {
        let files = matches!(source, Source::Files(_));
        if !self.has_project {
            return files.then_some(Drop::Create);
        }
        if let Source::Passage { .. } = source {
            let area = self.note.as_ref()?;
            let at = area.gap_near(at)?;
            return Some(Drop::Quote {
                note: area.note,
                at,
            });
        }
        if self.sidebar.is_some_and(|b| b.contains(&at)) {
            return match source {
                Source::Files(_) => Some(Drop::Add(self.folder_near(at))),
                Source::Rows(rows) => self.place_at(at, rows),
                Source::Tab { .. } | Source::Passage { .. } => None,
            };
        }
        // Thư mục và nhiều file một lúc thì không mở vào pane được
        if matches!(source, Source::Rows(_)) && source.item().is_none() {
            return None;
        }
        let main = self.main.filter(|b| b.contains(&at))?;
        if self.home || self.panes.is_empty() {
            return Some(Drop::Pane(0));
        }
        let pane = self
            .panes
            .iter()
            .position(|p| at.x < p.bounds.right())
            .unwrap_or(self.panes.len() - 1);
        if !files && self.panes[pane].strip().contains(&at) {
            let index = self.panes[pane]
                .tabs
                .iter()
                .position(|t| at.x < t.center().x)
                .unwrap_or(self.panes[pane].tabs.len());
            return Some(Drop::Strip { pane, index });
        }
        if self.panes.len() == 2 {
            return Some(Drop::Pane(pane));
        }
        let part = (at.x - main.left()) / main.size.width;
        let edge = if part < motion::EDGE_ZONE {
            Some(Side::Left)
        } else if part > 1.0 - motion::EDGE_ZONE {
            Some(Side::Right)
        } else {
            None
        };
        match edge {
            // Ghi chú chỉ có một editor nên tab duy nhất không có gì để chia
            Some(_) if alone && matches!(source.kind(), Some(TabKind::Note(_))) => None,
            Some(side) => Some(Drop::Edge(side)),
            None => Some(Drop::Pane(0)),
        }
    }

    /// Hàng ở ngay con trỏ.
    fn row_under(&self, at: Point<Pixels>) -> Option<(Row, f32)> {
        self.list.view.filter(|v| v.contains(&at))?;
        self.list.row_at(at.y)
    }

    /// Thư mục có hàng của nó, hoặc một hàng nằm trong nó, ở ngay con trỏ.
    fn folder_near(&self, at: Point<Pixels>) -> Option<FolderId> {
        let (row, _) = self.row_under(at)?;
        row.entry.folder().or(row.parent)
    }

    /// Thư mục đang gập ở ngay con trỏ.
    pub fn closed_folder_at(&self, at: Point<Pixels>) -> Option<FolderId> {
        let (row, _) = self.row_under(at)?;
        row.entry.folder().filter(|_| !row.open)
    }

    /// Mép hàng là xếp cạnh, giữa thư mục là đưa vào trong. Có dời được không thì `Library::plan` quyết.
    fn place_at(&self, at: Point<Pixels>, dragged: &[Entry]) -> Option<Drop> {
        let out = Some(Drop::Place(Spot::Into(None)));
        if self.list.head.is_some_and(|b| b.contains(&at)) {
            let gather = dragged.iter().any(|e| e.item().is_some());
            return if gather { Some(Drop::Group) } else { out };
        }
        let Some((row, part)) = self.row_under(at) else {
            let foot = self.sidebar?.bottom() - px(size::STATUSBAR);
            let last = self.list.view.or(self.list.head)?;
            return out.filter(|_| at.y >= last.bottom() && at.y < foot);
        };
        let edge = metrics::INTO_EDGE;
        let beside = |row, after| Spot::Beside { row, after };
        let spot = match row.entry.folder() {
            Some(_) if part < edge => beside(row.entry, false),
            // Mép dưới của thư mục đang mở là ngay trên hàng đầu tiên bên trong
            Some(id) if part > 1.0 - edge => {
                let next = self.list.position(row.entry).map(|i| i + 1);
                let inner = next.and_then(|i| self.list.rows.get(i));
                match inner.filter(|r| r.parent == Some(id)) {
                    Some(first) => beside(first.entry, false),
                    None if row.open => Spot::Into(Some(id)),
                    None => beside(row.entry, true),
                }
            }
            Some(id) => Spot::Into(Some(id)),
            None => beside(row.entry, part >= 0.5),
        };
        Some(Drop::Place(spot))
    }

    /// Cây trong sidebar đang được kéo sát mép: tốc độ cuộn của nó.
    pub fn list_pull(&self, at: Point<Pixels>) -> Option<f32> {
        let speed = pull(self.list.view.filter(|v| v.contains(&at))?, at);
        (speed != 0.0).then_some(speed)
    }

    /// Cuộn cây trong sidebar. `false`: đã hết chỗ cuộn.
    pub fn roll_list(&mut self, by: Pixels) -> bool {
        let list = &mut self.list;
        let Some(scroll) = &list.scroll else {
            return false;
        };
        let moved = roll(scroll, by);
        list.top += moved;
        moved != px(0.)
    }

    /// Khung vẽ vùng nhận.
    pub fn zone(&self, drop: Drop) -> Option<Bounds<Pixels>> {
        match drop {
            Drop::Edge(side) => {
                let mut b = self.panes.first()?.content();
                b.size.width /= 2.0;
                if side == Side::Right {
                    b.origin.x += b.size.width;
                }
                Some(b)
            }
            Drop::Pane(_) if self.home || self.panes.is_empty() => self.main,
            Drop::Pane(i) => Some(self.panes.get(i)?.content()),
            _ => None,
        }
    }

    /// Vạch chèn cạnh một hàng: đầu trái và bề rộng. Thụt vào theo cấp của hàng, bắt đầu ngay cột icon, để thấy rõ
    /// dòng đang kéo sẽ nằm ở cấp nào.
    pub fn insert_line(&self, row: Entry, after: bool) -> Option<(Point<Pixels>, Pixels)> {
        let list = &self.list;
        let (view, index) = (list.view?, list.position(row)?);
        // Giữa khe 1 px của hai hàng
        let y = list.row_top(index + usize::from(after)) - px(0.5);
        let depth = list.rows[index].depth as f32;
        let indent = px(depth * metrics::TREE_INDENT + metrics::ICON_SM);
        (y >= view.top() - px(2.) && y <= view.bottom() + px(2.))
            .then_some((point(view.left() + indent, y), view.size.width - indent))
    }

    /// Khung quanh thư mục sẽ nhận: hàng của nó và mọi hàng đang thấy bên trong. `None`: cả cây.
    pub fn folder_block(&self, folder: Option<FolderId>) -> Option<Bounds<Pixels>> {
        let list = &self.list;
        let Some(folder) = folder else {
            return list.view.or(list.head);
        };
        let from = list.position(Entry::Folder(folder))?;
        let depth = list.rows[from].depth;
        let inside = list.rows[from + 1..].iter();
        let len = inside.take_while(|r| r.depth > depth).count();
        list.block(from, from + 1 + len)
    }

    /// Vạch chèn giữa hai khối của ghi chú, tương tự.
    pub fn quote_line(&self, at: usize) -> Option<(Point<Pixels>, Pixels)> {
        let area = self.note.as_ref()?;
        let (y, _) = area.gaps.iter().find(|(_, gap)| *gap == at)?;
        area.sees(*y).then_some((point(area.left, *y), area.width))
    }

    /// Vạch chèn trong dải tab: đỉnh của vạch.
    pub fn tab_line(&self, pane: usize, index: usize) -> Option<Point<Pixels>> {
        let pane = self.panes.get(pane)?;
        let x = match pane.tabs.get(index) {
            Some(tab) => tab.left(),
            None => pane.tabs.last()?.right(),
        };
        Some(point(
            x.clamp(pane.bounds.left(), pane.bounds.right() - px(2.)),
            pane.bounds.top(),
        ))
    }
}

/// Bấm xuống nhưng chưa di đủ xa để thành kéo.
#[derive(Clone, Debug)]
struct Press {
    source: Source,
    label: SharedString,
    at: Point<Pixels>,
}

#[derive(Clone, Debug)]
pub struct Active {
    pub source: Source,
    pub label: SharedString,
}

/// Chỉ báo khi bắt đầu và kết thúc kéo; vị trí con trỏ nằm ở `DragLayer`.
#[derive(Default)]
pub struct Drag {
    press: Option<Press>,
    pub active: Option<Active>,
}

pub struct Dropped {
    pub source: Source,
    pub drop: Drop,
}

impl EventEmitter<Dropped> for Drag {}

impl Drag {
    pub fn press(&mut self, source: Source, label: SharedString, at: Point<Pixels>) {
        self.press = Some(Press { source, label, at });
    }

    /// Đủ 4 px thì bắt đầu kéo. Trả về `true` khi đang kéo.
    pub fn moved(&mut self, at: Point<Pixels>, held: bool, cx: &mut Context<Self>) -> bool {
        if !held {
            // Nhả chuột ngoài cửa sổ: không có sự kiện nhả, chỉ thấy chuột di mà không bấm
            self.cancel(cx);
            return false;
        }
        if self.active.is_none()
            && let Some(press) = &self.press
            && f64::from(at.x - press.at.x).hypot(f64::from(at.y - press.at.y))
                >= f64::from(motion::DRAG_THRESHOLD)
            && let Some(press) = self.press.take()
        {
            self.active = Some(Active {
                source: press.source,
                label: press.label,
            });
            cx.notify();
        }
        self.active.is_some()
    }

    /// Đang kéo một đoạn PDF.
    pub fn quoting(&self) -> bool {
        let source = self.active.as_ref().map(|a| &a.source);
        matches!(source, Some(Source::Passage { .. }))
    }

    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// File từ hệ điều hành vừa vào cửa sổ.
    pub fn files(&mut self, paths: Vec<PathBuf>, label: SharedString, cx: &mut Context<Self>) {
        let source = Source::Files(paths);
        if self.active.as_ref().is_none_or(|a| a.source != source) {
            self.press = None;
            self.active = Some(Active { source, label });
            cx.notify();
        }
    }

    /// Nhả chuột. `None` là thả ra ngoài mọi đích.
    pub fn finish(&mut self, drop: Option<Drop>, cx: &mut Context<Self>) {
        self.press = None;
        if let Some(active) = self.active.take() {
            if let Some(drop) = drop {
                cx.emit(Dropped {
                    source: active.source,
                    drop,
                });
            }
            cx.notify();
        }
    }

    /// `true` khi có thứ đang kéo để hủy.
    pub fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        self.press = None;
        let was = self.active.take().is_some();
        if was {
            cx.notify();
        }
        was
    }

    /// Hàng này của sidebar đang được kéo.
    pub fn lifts(&self, entry: Entry) -> bool {
        let source = self.active.as_ref().map(|a| &a.source);
        matches!(source, Some(Source::Rows(rows)) if rows.contains(&entry))
    }

    pub fn tab(&self) -> Option<TabId> {
        match &self.active.as_ref()?.source {
            Source::Tab { id, .. } => Some(*id),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::bounds;

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        bounds(point(px(x), px(y)), area(px(w), px(h)))
    }

    const FOLDER: FolderId = FolderId(1);

    /// Thư mục 1 đang mở, bên trong có PDF 9; thư mục 2 đang gập; rồi PDF 1, ghi chú 1 và PDF 2 ở ngoài.
    fn rows() -> Vec<Row> {
        let row = |entry| Row {
            entry,
            depth: 0,
            parent: None,
            open: false,
        };
        vec![
            Row {
                open: true,
                ..row(Entry::Folder(FOLDER))
            },
            Row {
                depth: 1,
                parent: Some(FOLDER),
                ..row(pdf_row(9))
            },
            row(Entry::Folder(FolderId(2))),
            row(pdf_row(1)),
            row(note_row(1)),
            row(pdf_row(2)),
        ]
    }

    fn pdf_row(id: i64) -> Entry {
        ItemId::Pdf(DocId(id)).into()
    }

    fn note_row(id: i64) -> Entry {
        ItemId::Note(NoteId(id)).into()
    }

    fn geometry(panes: usize) -> Geometry {
        let width = 1000.0 / panes as f32;
        Geometry {
            sidebar: Some(b(0., 36., 256., 800.)),
            list: ListArea {
                head: Some(b(6., 36., 244., 28.)),
                view: Some(b(6., 64., 244., 6.0 * metrics::ROW_STEP)),
                top: px(64.),
                rows: Rc::new(rows()),
                scroll: None,
            },
            side_view: None,
            main: Some(b(256., 36., 1000., 800.)),
            panes: (0..panes)
                .map(|i| PaneArea {
                    bounds: b(256. + i as f32 * width, 36., width, 800.),
                    tabs: vec![
                        b(256. + i as f32 * width, 36., 150., 34.),
                        b(406. + i as f32 * width, 36., 150., 34.),
                    ],
                })
                .collect(),
            has_project: true,
            home: false,
            note: None,
            layer: None,
        }
    }

    fn pdf() -> Source {
        Source::Rows(vec![pdf_row(1)])
    }
    fn note() -> Source {
        Source::Rows(vec![note_row(1)])
    }

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn one_pane_has_quarter_edges() {
        let g = geometry(1);
        assert_eq!(
            g.drop_at(at(500., 400.), &pdf(), false),
            Some(Drop::Edge(Side::Left))
        );
        assert_eq!(
            g.drop_at(at(507., 400.), &pdf(), false),
            Some(Drop::Pane(0))
        );
        assert_eq!(
            g.drop_at(at(1005., 400.), &pdf(), false),
            Some(Drop::Pane(0))
        );
        assert_eq!(
            g.drop_at(at(1010., 400.), &pdf(), false),
            Some(Drop::Edge(Side::Right))
        );
        assert_eq!(g.drop_at(at(1010., 400.), &note(), true), None);
        assert_eq!(
            g.zone(Drop::Edge(Side::Right)),
            Some(b(756., 70., 500., 740.))
        );
    }

    #[test]
    fn two_panes_never_offer_a_third() {
        let g = geometry(2);
        assert_eq!(
            g.drop_at(at(260., 400.), &pdf(), false),
            Some(Drop::Pane(0))
        );
        assert_eq!(
            g.drop_at(at(1250., 400.), &pdf(), false),
            Some(Drop::Pane(1))
        );
    }

    #[test]
    fn strip_index_follows_tab_middles() {
        let g = geometry(1);
        let strip = |x| g.drop_at(at(x, 50.), &pdf(), false);
        assert_eq!(strip(300.), Some(Drop::Strip { pane: 0, index: 0 }));
        assert_eq!(strip(340.), Some(Drop::Strip { pane: 0, index: 1 }));
        assert_eq!(strip(900.), Some(Drop::Strip { pane: 0, index: 2 }));
    }

    #[test]
    fn a_row_goes_beside_any_row_and_into_folders() {
        let g = geometry(1);
        let drop = |y, s: &Source| g.drop_at(at(100., y), s, false);
        let beside = |row, after| Some(Drop::Place(Spot::Beside { row, after }));
        let into = |to| Some(Drop::Place(Spot::Into(to)));
        let folder = Source::Rows(vec![Entry::Folder(FolderId(2))]);
        // Hàng ở 64, 93, 122, 151, 180, 209. Mọi loại xếp cạnh nhau được
        for source in [&pdf(), &note(), &folder] {
            assert_eq!(drop(66., source), beside(Entry::Folder(FOLDER), false));
            assert_eq!(drop(78., source), into(Some(FOLDER)));
            assert_eq!(drop(90., source), beside(pdf_row(9), false));
            assert_eq!(drop(112., source), beside(pdf_row(9), true));
            assert_eq!(drop(149., source), beside(Entry::Folder(FolderId(2)), true));
            assert_eq!(drop(155., source), beside(pdf_row(1), false));
            assert_eq!(drop(200., source), beside(note_row(1), true));
            assert_eq!(drop(700., source), into(None));
        }
        // Hàng nút: gom vào thư mục mới, trừ khi chỉ kéo thư mục
        assert_eq!(drop(50., &pdf()), Some(Drop::Group));
        assert_eq!(drop(50., &folder), into(None));
        assert_eq!(g.closed_folder_at(at(100., 130.)), Some(FolderId(2)));
        assert_eq!(g.closed_folder_at(at(100., 70.)), None);
        assert_eq!(g.folder_block(Some(FOLDER)), Some(b(6., 64., 244., 57.)));
        assert_eq!(g.folder_block(None), g.list.view);
        // Vạch chèn thụt theo cấp
        let (line, width) = g.insert_line(pdf_row(9), false).unwrap();
        assert_eq!(
            line,
            point(px(6. + metrics::TREE_INDENT + metrics::ICON_SM), px(92.5))
        );
        assert_eq!(width, px(244. - metrics::TREE_INDENT - metrics::ICON_SM));
    }

    #[test]
    fn folders_and_many_rows_do_not_open_in_panes() {
        let g = geometry(1);
        let many = Source::Rows(vec![pdf_row(1), pdf_row(2)]);
        let folder = Source::Rows(vec![Entry::Folder(FOLDER)]);
        assert_eq!(g.drop_at(at(700., 400.), &many, false), None);
        assert_eq!(g.drop_at(at(700., 400.), &folder, false), None);
    }

    #[test]
    fn files_add_create_or_open_by_place() {
        let files = Source::Files(vec!["a.pdf".into()]);
        let mut g = geometry(1);
        assert_eq!(
            g.drop_at(at(100., 400.), &files, false),
            Some(Drop::Add(None))
        );
        assert_eq!(
            g.drop_at(at(100., 130.), &files, false),
            Some(Drop::Add(Some(FolderId(2))))
        );
        assert_eq!(g.drop_at(at(700., 50.), &files, false), Some(Drop::Pane(0)));
        g.has_project = false;
        assert_eq!(g.drop_at(at(100., 400.), &files, false), Some(Drop::Create));
        assert_eq!(g.drop_at(at(100., 400.), &pdf(), false), None);
    }
}
