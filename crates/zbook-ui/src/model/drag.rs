//! Kéo thả trong app. Không dùng `on_drag` của GPUI: ngưỡng của nó cố định 2 px, và mỗi lần chuột di nó vẽ lại cả
//! cửa sổ, bỏ qua view đã cache. Ở đây chỉ `DragLayer` vẽ lại (07 mục 10.2).

use super::library::Group;
use crate::service::ItemId;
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
use zbook_core::{DocId, NoteId};

/// Thứ đang được kéo.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Row {
        item: ItemId,
        index: usize,
    },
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
            Self::Row { item, .. } => Some((*item).into()),
            Self::Tab { kind, .. } => Some(*kind),
            Self::Files(_) | Self::Passage { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// Chèn trước hàng `index` của nhóm.
    Reorder {
        group: Group,
        index: usize,
    },
    /// Mở pane mới ở bên này.
    Edge(Side),
    Pane(usize),
    /// Trong dải tab, trước tab `index`.
    Strip {
        pane: usize,
        index: usize,
    },
    /// Chỉ thêm vào project.
    Add,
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
            Self::Reorder { .. } | Self::Add | Self::Create | Self::Quote { .. } => None,
        }
    }
}

/// Vị trí thật của các vùng nhận, do từng view ghi lại khi vẽ. Lớp kéo đọc từ đây nên không cần ai vẽ lại.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub sidebar: Option<Bounds<Pixels>>,
    pub lists: [ListArea; 2],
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
        let view = self.scroll.bounds();
        if at.x < view.left() || at.x > view.right() {
            return 0.0;
        }
        let edge = metrics::DRAG_EDGE.min(f32::from(view.size.height) / 4.0);
        let deep = |inside: Pixels| (edge - f32::from(inside)).clamp(0.0, edge) / edge;
        (deep(view.bottom() - at.y) - deep(at.y - view.top())) * metrics::DRAG_EDGE_SPEED
    }

    /// Cuộn thêm `by`. `false`: đã hết chỗ cuộn.
    pub fn roll(&mut self, by: Pixels) -> bool {
        let old = self.scroll.offset();
        let y = (old.y - by).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(point(old.x, y));
        // Khung hình kế tiếp mới ghi lại các khe: dời trước để vạch đi cùng chữ
        for (gap, _) in &mut self.gaps {
            *gap += y - old.y;
        }
        y != old.y
    }
}

#[derive(Clone, Debug, Default)]
pub struct ListArea {
    pub view: Option<Bounds<Pixels>>,
    /// Tung độ của hàng đầu tiên, đã trừ phần cuộn.
    pub top: Pixels,
    pub count: usize,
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
                Source::Files(_) => Some(Drop::Add),
                Source::Row { item, .. } => self.reorder_at(at, Group::of(*item)),
                Source::Tab { .. } | Source::Passage { .. } => None,
            };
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

    fn reorder_at(&self, at: Point<Pixels>, group: Group) -> Option<Drop> {
        let list = &self.lists[group.index()];
        let view = list.view?;
        let (dx, dy) = metrics::REORDER_SLOP;
        let rows = px(list.count as f32 * metrics::ROW_STEP);
        let bottom = (list.top + rows).min(view.bottom());
        let inside = at.x >= view.left() - px(dx)
            && at.x <= view.right() + px(dx)
            && at.y >= view.top() - px(dy)
            && at.y <= bottom + px(dy);
        let row = ((at.y - list.top) / px(metrics::ROW_STEP)).round().max(0.0) as usize;
        inside.then_some(Drop::Reorder {
            group,
            index: row.min(list.count),
        })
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

    /// Vạch chèn khi xếp lại: đầu trái và bề rộng.
    pub fn insert_line(&self, group: Group, index: usize) -> Option<(Point<Pixels>, Pixels)> {
        let list = &self.lists[group.index()];
        let view = list.view?;
        // Giữa khe 1 px của hai hàng
        let y = list.top + px(index as f32 * metrics::ROW_STEP - 0.5);
        (y >= view.top() - px(2.) && y <= view.bottom() + px(2.))
            .then_some((point(view.left(), y), view.size.width))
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

    pub fn item(&self) -> Option<ItemId> {
        match &self.active.as_ref()?.source {
            Source::Row { item, .. } => Some(*item),
            _ => None,
        }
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

    fn geometry(panes: usize) -> Geometry {
        let width = 1000.0 / panes as f32;
        Geometry {
            sidebar: Some(b(0., 36., 256., 800.)),
            lists: [
                ListArea {
                    view: Some(b(6., 114., 244., 174.)),
                    top: px(114.),
                    count: 6,
                },
                ListArea {
                    view: Some(b(6., 330., 244., 116.)),
                    top: px(330.),
                    count: 4,
                },
            ],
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

    const PDF: Source = Source::Row {
        item: ItemId::Pdf(DocId(1)),
        index: 0,
    };
    const NOTE: Source = Source::Row {
        item: ItemId::Note(NoteId(1)),
        index: 0,
    };

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn one_pane_has_quarter_edges() {
        let g = geometry(1);
        assert_eq!(
            g.drop_at(at(500., 400.), &PDF, false),
            Some(Drop::Edge(Side::Left))
        );
        assert_eq!(g.drop_at(at(507., 400.), &PDF, false), Some(Drop::Pane(0)));
        assert_eq!(g.drop_at(at(1005., 400.), &PDF, false), Some(Drop::Pane(0)));
        assert_eq!(
            g.drop_at(at(1010., 400.), &PDF, false),
            Some(Drop::Edge(Side::Right))
        );
        assert_eq!(g.drop_at(at(1010., 400.), &NOTE, true), None);
        assert_eq!(
            g.zone(Drop::Edge(Side::Right)),
            Some(b(756., 70., 500., 740.))
        );
    }

    #[test]
    fn two_panes_never_offer_a_third() {
        let g = geometry(2);
        assert_eq!(g.drop_at(at(260., 400.), &PDF, false), Some(Drop::Pane(0)));
        assert_eq!(g.drop_at(at(1250., 400.), &PDF, false), Some(Drop::Pane(1)));
    }

    #[test]
    fn strip_index_follows_tab_middles() {
        let g = geometry(1);
        let strip = |x| g.drop_at(at(x, 50.), &PDF, false);
        assert_eq!(strip(300.), Some(Drop::Strip { pane: 0, index: 0 }));
        assert_eq!(strip(340.), Some(Drop::Strip { pane: 0, index: 1 }));
        assert_eq!(strip(900.), Some(Drop::Strip { pane: 0, index: 2 }));
    }

    #[test]
    fn rows_reorder_only_inside_their_group() {
        let g = geometry(1);
        let row = |y, s: &Source| g.drop_at(at(100., y), s, false);
        let pdf = |index| {
            Some(Drop::Reorder {
                group: Group::Pdf,
                index,
            })
        };
        assert_eq!(row(115., &PDF), pdf(0));
        assert_eq!(row(140., &PDF), pdf(1));
        assert_eq!(row(287., &PDF), pdf(6));
        assert_eq!(row(400., &PDF), None);
        assert_eq!(
            row(400., &NOTE),
            Some(Drop::Reorder {
                group: Group::Note,
                index: 2
            })
        );
    }

    #[test]
    fn files_add_create_or_open_by_place() {
        let files = Source::Files(vec!["a.pdf".into()]);
        let mut g = geometry(1);
        assert_eq!(g.drop_at(at(100., 400.), &files, false), Some(Drop::Add));
        assert_eq!(g.drop_at(at(700., 50.), &files, false), Some(Drop::Pane(0)));
        g.has_project = false;
        assert_eq!(g.drop_at(at(100., 400.), &files, false), Some(Drop::Create));
        assert_eq!(g.drop_at(at(100., 400.), &PDF, false), None);
    }
}
