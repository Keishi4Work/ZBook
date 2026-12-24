//! Pane và tab. Tối đa 2 pane là do kiểu dữ liệu (N8), không phải do view kiểm.

use crate::ids::{DocId, NoteId};
use arrayvec::ArrayVec;
use serde::{Deserialize, Serialize};

/// Nội dung một tab. `Progress` là tab Tiến độ, không phải file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum TabKind {
    Pdf(DocId),
    Note(NoteId),
    Progress,
}

/// Định danh một tab trong phiên; cùng một PDF ở hai pane là hai tab khác nhau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub kind: TabKind,
    /// Tab xem trước (chữ nghiêng). Mỗi pane có tối đa một.
    pub preview: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Thứ tự dùng gần nhất, cho `Ctrl+Tab`. Phần tử đầu là tab đang mở.
    pub recent: Vec<TabId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// Mở vào đâu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Pane đang focus. Bấm chuột luôn dùng cái này: app không tự chia pane.
    Focused,
    /// Pane kia (`Ctrl+Enter`, `Alt+click`, link trong note). Đang có một pane thì mở pane thứ hai.
    Other,
    /// Thả vào mép khi có 1 pane, hoặc vào pane bên đó khi có 2.
    Side(Side),
    /// Thả vào giữa pane có sẵn. `at` là khe chèn trong dải tab đang hiện, từ 0 đến số tab.
    Pane { index: usize, at: Option<usize> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    pub tab: TabId,
    pub pane: usize,
    /// Pane này vừa được tạo: giao diện chạy chuyển động mở pane.
    pub new_pane: bool,
    /// Tab đã có sẵn, chỉ chuyển tới (note chỉ có một editor).
    pub reused: bool,
}

/// Trạng thái pane và tab. Trường để riêng tư: mọi thay đổi đi qua hàm dưới đây. Đọc từ JSON thì tự
/// qua [`Workspace::repair`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedWorkspace")]
pub struct Workspace {
    panes: ArrayVec<Pane, 2>,
    focused: usize,
    next_tab: u64,
}

impl Workspace {
    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    /// 0 khi chưa có pane nào.
    pub fn focused(&self) -> usize {
        self.focused
    }

    pub fn focus(&mut self, pane: usize) {
        if pane < self.panes.len() {
            self.focused = pane;
        }
    }

    pub fn active_tab(&self) -> Option<Tab> {
        let pane = self.panes.get(self.focused)?;
        pane.tabs.get(pane.active).copied()
    }

    /// (pane, vị trí trong dải tab).
    pub fn find(&self, tab: TabId) -> Option<(usize, usize)> {
        (self.panes.iter().enumerate()).find_map(|(p, pane)| Some((p, pane.index_of(tab)?)))
    }

    /// `preview`: mở thử, thay tab xem trước đang có của pane đó.
    ///
    /// Note và Tiến độ đang mở ở đâu thì chuyển tới đó; riêng thả vào pane kia thì dời tab sang.
    /// PDF đã có trong pane đích thì cũng chỉ chuyển tới.
    pub fn open(&mut self, kind: TabKind, target: Target, preview: bool) -> Opened {
        let place = self.place(target, self.focused);
        if is_single(kind)
            && let Some((pane, index)) = self.find_kind(kind)
        {
            let tab = self.panes[pane].tabs[index].id;
            if let (Target::Side(_) | Target::Pane { .. }, Place::Pane(to, at)) = (target, place)
                && to != pane
                && let Some(moved) = self.move_tab(tab, Target::Pane { index: to, at })
            {
                return Opened {
                    reused: true,
                    ..moved
                };
            }
            return self.go_to(pane, tab, preview);
        }
        match place {
            Place::NewPane(side) => {
                let tab = self.new_tab(kind, preview);
                self.insert_pane(side, tab)
            }
            Place::Pane(pane, at) => {
                if let Some(index) = self.panes[pane].index_of_kind(kind) {
                    let tab = self.panes[pane].tabs[index].id;
                    return self.go_to(pane, tab, preview);
                }
                let tab = self.new_tab(kind, preview);
                self.insert_tab(pane, tab, at)
            }
        }
    }

    /// Kéo một tab đang mở. Kéo tab cuối khỏi một pane thì pane đó đóng. Tab đã kéo thành tab giữ lại.
    ///
    /// `Target::Other` là pane kia so với pane đang chứa tab. Kéo tab duy nhất ra mép: PDF thì mở thêm
    /// một bản ở pane mới, note thì không làm gì (`None`).
    pub fn move_tab(&mut self, tab: TabId, target: Target) -> Option<Opened> {
        let (from, index) = self.find(tab)?;
        let kind = self.panes[from].tabs[index].kind;
        match self.place(target, from) {
            Place::NewPane(side) => {
                let moved = if self.panes[from].tabs.len() > 1 {
                    self.panes[from].take(index)
                } else if is_single(kind) {
                    return None;
                } else {
                    self.panes[from].tabs[index].preview = false;
                    self.new_tab(kind, false)
                };
                Some(self.insert_pane(
                    side,
                    Tab {
                        preview: false,
                        ..moved
                    },
                ))
            }
            Place::Pane(to, at) if to == from => {
                let pane = &mut self.panes[from];
                if let Some(at) = at {
                    let moved = pane.tabs.remove(index);
                    let at = if at > index { at - 1 } else { at };
                    pane.tabs.insert(at.min(pane.tabs.len()), moved);
                }
                Some(self.go_to(from, tab, false))
            }
            Place::Pane(to, at) => {
                let moved = self.panes[from].take(index);
                let mut opened = match self.panes[to].index_of_kind(kind) {
                    Some(same) => {
                        let same = self.panes[to].tabs[same].id;
                        self.go_to(to, same, false)
                    }
                    None => self.insert_tab(
                        to,
                        Tab {
                            preview: false,
                            ..moved
                        },
                        at,
                    ),
                };
                if self.panes[from].tabs.is_empty() {
                    self.remove_pane(from);
                    opened.pane = self.focused;
                }
                Some(opened)
            }
        }
    }

    pub fn activate(&mut self, tab: TabId) -> bool {
        let Some((pane, index)) = self.find(tab) else {
            return false;
        };
        self.focused = pane;
        let pane = &mut self.panes[pane];
        pane.active = index;
        pane.recent.retain(|t| *t != tab);
        pane.recent.insert(0, tab);
        true
    }

    /// Giữ tab xem trước lại (đọc lâu, sửa, bấm đúp). `true` khi tab vừa đổi từ xem trước sang giữ lại.
    pub fn keep(&mut self, tab: TabId) -> bool {
        self.find(tab)
            .is_some_and(|(pane, index)| std::mem::take(&mut self.panes[pane].tabs[index].preview))
    }

    /// Đóng tab đang mở thì chuyển sang tab dùng gần nhất trong pane.
    pub fn close(&mut self, tab: TabId) -> Option<Tab> {
        let (pane, index) = self.find(tab)?;
        let closed = self.panes[pane].take(index);
        if self.panes[pane].tabs.is_empty() {
            self.remove_pane(pane);
        }
        Some(closed)
    }

    /// Gỡ PDF, xóa note: đóng mọi tab của nó.
    pub fn close_kind(&mut self, kind: TabKind) -> Vec<Tab> {
        let mut closed = Vec::new();
        while let Some((pane, index)) = self.find_kind(kind) {
            closed.extend(self.close(self.panes[pane].tabs[index].id));
        }
        closed
    }

    /// `Ctrl+\`: đang 2 pane thì đóng pane không focus, dồn tab của nó sang; đang 1 pane thì mở pane thứ hai
    /// với tab dùng gần nhất. Chỉ trả về `Some` khi có pane mới.
    ///
    /// Tab dùng gần nhất là tab đứng sau tab đang mở trong `recent`. Pane chỉ có một PDF thì mở PDF đó ở cả
    /// hai bên; chỉ có một note thì không làm gì.
    pub fn toggle_split(&mut self) -> Option<Opened> {
        if self.panes.len() == 2 {
            let other = self.panes.remove(1 - self.focused);
            self.focused = 0;
            self.panes[0].absorb(other);
            return None;
        }
        let pane = self.panes.first()?;
        let tab = pane.recent.get(1).or(pane.recent.first()).copied()?;
        self.move_tab(tab, Target::Side(Side::Right))
    }

    /// Trả lại các pane và tab như lúc chụp `before`. `TabId` đã cấp từ đó tới giờ không dùng lại.
    pub fn restore(&mut self, before: Self) {
        let next_tab = self.next_tab.max(before.next_tab);
        *self = Self { next_tab, ..before };
    }

    /// Hai bố cục có cùng các tab ở cùng chỗ, không kể đang mở tab nào.
    pub fn same_tabs(&self, other: &Self) -> bool {
        let tabs = |w: &Self| w.panes.iter().map(|p| p.tabs.clone()).collect::<Vec<_>>();
        tabs(self) == tabs(other)
    }

    /// Chuyển sang tab kế theo thứ tự dùng gần nhất trong pane đang focus (nhấn nhanh `Ctrl+Tab`).
    /// Danh sách khi giữ phím lấy từ [`Pane::recent`], thả ra thì gọi [`Workspace::activate`].
    pub fn cycle_recent(&mut self) -> Option<TabId> {
        let next = *self.panes.get(self.focused)?.recent.get(1)?;
        self.activate(next).then_some(next)
    }

    /// Bất biến: không pane rỗng, `active` và `focused` hợp lệ, tối đa một tab xem trước mỗi pane, note không lặp,
    /// `TabId` không trùng. Dữ liệu đọc từ `layout_json` phải qua đây.
    pub fn repair(mut self) -> Self {
        let mut ids: Vec<TabId> = Vec::new();
        let mut singles: Vec<TabKind> = Vec::new();
        let all = || self.panes.iter().flat_map(|p| &p.tabs);
        let ids_usable = all().all(|t| t.id.0 < MAX_TAB_ID);
        self.next_tab = if ids_usable {
            let top = all().map(|t| t.id.0 + 1).max().unwrap_or(0);
            top.max(Some(self.next_tab).filter(|n| *n < MAX_TAB_ID).unwrap_or(0))
        } else {
            0
        };
        for pane in &mut self.panes {
            let active = pane.tabs.get(pane.active).map(|t| (t.id, t.kind));
            let mut kinds: Vec<TabKind> = Vec::new();
            let mut seen_preview = false;
            pane.tabs.retain_mut(|tab| {
                if kinds.contains(&tab.kind) || singles.contains(&tab.kind) {
                    return false;
                }
                kinds.push(tab.kind);
                if is_single(tab.kind) {
                    singles.push(tab.kind);
                }
                if !ids_usable || ids.contains(&tab.id) {
                    tab.id = TabId(self.next_tab);
                    self.next_tab += 1;
                }
                ids.push(tab.id);
                tab.preview &= !seen_preview;
                seen_preview |= tab.preview;
                true
            });

            let mut recent: Vec<TabId> = Vec::with_capacity(pane.tabs.len());
            for id in pane
                .recent
                .iter()
                .copied()
                .chain(pane.tabs.iter().map(|t| t.id))
            {
                if pane.index_of(id).is_some() && !recent.contains(&id) {
                    recent.push(id);
                }
            }
            pane.active = active
                .and_then(|(_, kind)| pane.index_of_kind(kind))
                .or_else(|| pane.index_of(*recent.first()?))
                .unwrap_or(0);
            if let Some(open) = pane.tabs.get(pane.active) {
                recent.retain(|id| *id != open.id);
                recent.insert(0, open.id);
            }
            pane.recent = recent;
        }
        let empty_before_focus = (self.panes.iter().take(self.focused))
            .filter(|p| p.tabs.is_empty())
            .count();
        self.panes.retain(|p| !p.tabs.is_empty());
        self.focused = (self.focused - empty_before_focus).min(self.panes.len().saturating_sub(1));
        self
    }

    fn find_kind(&self, kind: TabKind) -> Option<(usize, usize)> {
        (self.panes.iter().enumerate()).find_map(|(p, pane)| Some((p, pane.index_of_kind(kind)?)))
    }

    /// `from` là pane mà [`Target::Other`] lấy làm mốc.
    fn place(&self, target: Target, from: usize) -> Place {
        let two = self.panes.len() == 2;
        match target {
            _ if self.panes.is_empty() => Place::NewPane(Side::Right),
            Target::Focused => Place::Pane(self.focused, None),
            Target::Other if two => Place::Pane(1 - from, None),
            Target::Other => Place::NewPane(Side::Right),
            Target::Side(side) if two => Place::Pane(usize::from(side == Side::Right), None),
            Target::Side(side) => Place::NewPane(side),
            Target::Pane { index, at } => Place::Pane(index.min(self.panes.len() - 1), at),
        }
    }

    fn new_tab(&mut self, kind: TabKind, preview: bool) -> Tab {
        let id = TabId(self.next_tab);
        self.next_tab += 1;
        Tab { id, kind, preview }
    }

    fn go_to(&mut self, pane: usize, tab: TabId, preview: bool) -> Opened {
        self.activate(tab);
        if !preview {
            self.keep(tab);
        }
        Opened {
            tab,
            pane,
            new_pane: false,
            reused: true,
        }
    }

    fn insert_pane(&mut self, side: Side, tab: Tab) -> Opened {
        let pane = match side {
            Side::Left => 0,
            Side::Right => self.panes.len(),
        };
        self.panes.insert(
            pane,
            Pane {
                tabs: vec![tab],
                active: 0,
                recent: vec![tab.id],
            },
        );
        self.focused = pane;
        Opened {
            tab: tab.id,
            pane,
            new_pane: true,
            reused: false,
        }
    }

    fn insert_tab(&mut self, pane: usize, tab: Tab, at: Option<usize>) -> Opened {
        let tabs = &mut self.panes[pane];
        let old = tabs.tabs.iter().position(|t| t.preview);
        let mut at = at.unwrap_or(tabs.tabs.len());
        if tab.preview
            && let Some(old) = old
        {
            tabs.take(old);
            at = old;
        }
        tabs.tabs.insert(at.min(tabs.tabs.len()), tab);
        self.activate(tab.id);
        Opened {
            tab: tab.id,
            pane,
            new_pane: false,
            reused: false,
        }
    }

    fn remove_pane(&mut self, pane: usize) {
        self.panes.remove(pane);
        if self.focused > pane || self.focused >= self.panes.len() {
            self.focused = self.focused.saturating_sub(1);
        }
    }
}

impl Pane {
    fn index_of(&self, tab: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == tab)
    }

    fn index_of_kind(&self, kind: TabKind) -> Option<usize> {
        self.tabs.iter().position(|t| t.kind == kind)
    }

    /// Lấy một tab ra. Tab đang mở bị lấy thì mở tab dùng gần nhất.
    fn take(&mut self, index: usize) -> Tab {
        let tab = self.tabs.remove(index);
        self.recent.retain(|t| *t != tab.id);
        let open = self.recent.first().and_then(|t| self.index_of(*t));
        self.active = open.unwrap_or(0);
        tab
    }

    /// Dồn tab của pane khác vào cuối. Tab đang mở giữ nguyên; PDF có ở cả hai bên thì còn một.
    fn absorb(&mut self, other: Pane) {
        let has_preview = self.tabs.iter().any(|t| t.preview);
        for mut tab in other.tabs {
            if self.index_of_kind(tab.kind).is_none() {
                tab.preview &= !has_preview;
                self.tabs.push(tab);
            }
        }
        let moved = other
            .recent
            .into_iter()
            .filter(|t| self.index_of(*t).is_some());
        let moved: Vec<TabId> = moved.collect();
        self.recent.extend(moved);
    }
}

/// Số lớn hơn mức này chỉ có trong dữ liệu hỏng; đánh số lại để không tràn.
const MAX_TAB_ID: u64 = u64::MAX / 2;

#[derive(Clone, Copy)]
enum Place {
    Pane(usize, Option<usize>),
    NewPane(Side),
}

/// Chỉ mở được một chỗ: note có một editor, Tiến độ có một tab mỗi project.
fn is_single(kind: TabKind) -> bool {
    !matches!(kind, TabKind::Pdf(_))
}

/// Dạng đọc từ JSON: số pane có thể sai.
#[derive(Default, Deserialize)]
#[serde(default)]
struct SavedWorkspace {
    panes: Vec<Pane>,
    focused: usize,
    next_tab: u64,
}

impl From<SavedWorkspace> for Workspace {
    fn from(saved: SavedWorkspace) -> Self {
        let mut panes = saved.panes.into_iter();
        let mut kept: ArrayVec<Pane, 2> = panes.by_ref().take(2).collect();
        if let Some(last) = kept.last_mut() {
            for extra in panes {
                last.tabs.extend(extra.tabs);
            }
        }
        Self {
            panes: kept,
            focused: saved.focused,
            next_tab: saved.next_tab,
        }
        .repair()
    }
}

/// Khóa sắp xếp dạng phân số cho `sort_key`: kéo xếp chỉ sửa một dòng. `None` là đầu hoặc cuối danh sách.
///
/// So khóa theo thứ tự byte (`BINARY` của SQLite). Khóa gồm phần nguyên, ký tự đầu cho biết độ dài, rồi
/// phần lẻ; nhờ vậy thêm mãi vào cuối chỉ dài ra theo logarit. `before >= after` thì bỏ qua `after`.
pub fn sort_key_between(before: Option<&str>, after: Option<&str>) -> String {
    let after = after.filter(|a| before.is_none_or(|b| b < *a));
    let (Some(before), Some(after)) = (
        before.map_or(Some(None), |k| split_key(k).map(Some)),
        after.map_or(Some(None), |k| split_key(k).map(Some)),
    ) else {
        return foreign_key_between(before.unwrap_or(""), after);
    };
    match (before, after) {
        (None, None) => "a0".to_owned(),
        (None, Some((LOWEST_INT, frac))) => {
            format!("{LOWEST_INT}{}", midpoint("", Some(frac)))
        }
        (None, Some((int, ""))) => {
            step(int, false).unwrap_or_else(|| format!("{LOWEST_INT}{}", midpoint("", None)))
        }
        (None, Some((int, _))) => int.to_owned(),
        (Some((int, frac)), None) => match step(int, true) {
            Some(int) => int,
            None => format!("{int}{}", midpoint(frac, None)),
        },
        (Some((int, frac)), Some((next_int, next_frac))) => {
            if int == next_int {
                return format!("{int}{}", midpoint(frac, Some(next_frac)));
            }
            match step(int, true) {
                Some(up) if up.as_str() < next_int || (up == next_int && !next_frac.is_empty()) => {
                    up
                }
                _ => format!("{int}{}", midpoint(frac, None)),
            }
        }
    }
}

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// Phần nguyên nhỏ nhất; không dùng một mình vì không còn gì đứng trước nó.
const LOWEST_INT: &str = "A00000000000000000000000000";

fn digit(c: u8) -> Option<usize> {
    DIGITS.iter().position(|d| *d == c)
}

/// Tách khóa do hàm này sinh ra thành phần nguyên và phần lẻ. `None` nếu là khóa lạ.
fn split_key(key: &str) -> Option<(&str, &str)> {
    let head = key.bytes().next()?;
    let len = match head {
        b'a'..=b'z' => usize::from(head - b'a') + 2,
        b'A'..=b'Z' => usize::from(b'Z' - head) + 2,
        _ => return None,
    };
    let ok = key.bytes().all(|c| digit(c).is_some()) && key != LOWEST_INT;
    let (int, frac) = (key.get(..len)?, key.get(len..)?);
    (ok && !frac.ends_with('0')).then_some((int, frac))
}

/// Tăng hoặc giảm phần nguyên một đơn vị. `None` khi hết chỗ.
fn step(int: &str, up: bool) -> Option<String> {
    let mut out = int.as_bytes().to_vec();
    let (wrap, fresh) = if up { (b'z', b'0') } else { (b'0', b'z') };
    for c in out[1..].iter_mut().rev() {
        if *c != wrap {
            let at = digit(*c)?;
            *c = DIGITS[if up { at + 1 } else { at - 1 }];
            return String::from_utf8(out).ok().filter(|k| k != LOWEST_INT);
        }
        *c = fresh;
    }
    // Hết số ở độ dài này: đổi ký tự đầu. `Z` và `a` cùng độ dài, càng xa hai chữ đó càng dài.
    match (out[0], up) {
        (b'z', true) | (b'A', false) => return None,
        (b'Z', true) => out[0] = b'a',
        (b'a', false) => out[0] = b'Z',
        (head, _) => {
            out[0] = if up { head + 1 } else { head - 1 };
            if up == (head >= b'a') {
                out.push(fresh);
            } else {
                out.pop();
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Phần lẻ nằm giữa `a` và `b` (`None` là 1). `a < b`, cả hai không kết thúc bằng `0`.
fn midpoint(a: &str, b: Option<&str>) -> String {
    let (a, b) = (a.as_bytes(), b.map(str::as_bytes));
    let mut out = Vec::new();
    let mut i = 0;
    let at = |s: &[u8], i: usize| s.get(i).and_then(|c| digit(*c));
    // Phần đầu giống nhau
    if let Some(b) = b {
        while let Some(d) = at(b, i).filter(|d| *d == at(a, i).unwrap_or(0)) {
            out.push(DIGITS[d]);
            i += 1;
        }
    }
    let mut high = b.and_then(|b| at(b, i)).unwrap_or(DIGITS.len());
    let more = b.is_some_and(|b| b.len() > i + 1);
    loop {
        let low = at(a, i).unwrap_or(0);
        if high - low > 1 {
            out.push(DIGITS[(low + high) / 2]);
            break;
        }
        if high < DIGITS.len() && more {
            out.push(DIGITS[high]);
            break;
        }
        out.push(DIGITS[low]);
        high = DIGITS.len();
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Khóa không do ta sinh ra: nối thêm vào `before` sao cho vẫn đứng trước `after`.
fn foreign_key_between(before: &str, after: Option<&str>) -> String {
    let rest = after.and_then(|a| a.strip_prefix(before));
    let mut out = before.to_owned();
    for c in rest.unwrap_or("").chars() {
        if c > '1' {
            let below = DIGITS[..32].iter().rfind(|d| char::from(**d) < c);
            out.push(char::from(*below.unwrap_or(&b'1')));
            return out;
        }
        if c > '!' {
            out.push(if c > '0' { '0' } else { '!' });
            break;
        }
        out.push(c);
    }
    out.push('V');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const PDF: TabKind = TabKind::Pdf(DocId(1));
    const PDF2: TabKind = TabKind::Pdf(DocId(2));
    const PDF3: TabKind = TabKind::Pdf(DocId(3));
    const NOTE: TabKind = TabKind::Note(NoteId(1));

    fn check(w: &Workspace) -> Result<(), String> {
        let ensure = |ok: bool, what: &str| ok.then_some(()).ok_or(format!("{what}: {w:?}"));
        ensure(w.panes().len() <= 2, "quá hai pane")?;
        ensure(w.focused() < w.panes().len().max(1), "focus sai")?;
        let mut ids = Vec::new();
        let mut singles = Vec::new();
        for p in w.panes() {
            ensure(!p.tabs.is_empty(), "pane rỗng")?;
            ensure(p.active < p.tabs.len(), "active sai")?;
            ensure(
                p.tabs.iter().filter(|t| t.preview).count() <= 1,
                "hai tab xem trước",
            )?;
            ensure(
                p.recent.first() == Some(&p.tabs[p.active].id),
                "recent sai đầu",
            )?;
            let mut a: Vec<u64> = p.recent.iter().map(|t| t.0).collect();
            let mut b: Vec<u64> = p.tabs.iter().map(|t| t.id.0).collect();
            ids.extend(b.clone());
            a.sort_unstable();
            b.sort_unstable();
            ensure(a == b, "recent lệch tabs")?;
            for (i, t) in p.tabs.iter().enumerate() {
                ensure(p.index_of_kind(t.kind) == Some(i), "trùng trong một pane")?;
                if is_single(t.kind) {
                    ensure(!singles.contains(&t.kind), "note mở hai chỗ")?;
                    singles.push(t.kind);
                }
            }
        }
        ensure(ids.iter().all(|i| *i < w.next_tab), "next_tab sai")?;
        ids.sort_unstable();
        ids.dedup();
        let count: usize = w.panes().iter().map(|p| p.tabs.len()).sum();
        ensure(ids.len() == count, "TabId trùng")
    }

    /// Bố cục dạng chữ: `*` là tab đang mở, `~` là xem trước, `[]` là pane đang focus.
    fn show(w: &Workspace) -> String {
        check(w).unwrap();
        let panes = w.panes().iter().enumerate().map(|(i, p)| {
            let tabs = p.tabs.iter().enumerate().map(|(k, t)| {
                let name = match t.kind {
                    TabKind::Pdf(d) => format!("p{}", d.0),
                    TabKind::Note(n) => format!("n{}", n.0),
                    TabKind::Progress => "tiến độ".into(),
                };
                let open = if k == p.active { "*" } else { "" };
                let preview = if t.preview { "~" } else { "" };
                format!("{preview}{name}{open}")
            });
            let tabs = tabs.collect::<Vec<_>>().join(" ");
            if i == w.focused() {
                format!("[{tabs}]")
            } else {
                tabs
            }
        });
        panes.collect::<Vec<_>>().join(" | ")
    }

    fn with(tabs: &[(TabKind, Target)]) -> Workspace {
        let mut w = Workspace::default();
        for (kind, target) in tabs {
            w.open(*kind, *target, false);
        }
        w
    }

    fn id(w: &Workspace, pane: usize, tab: usize) -> TabId {
        w.panes()[pane].tabs[tab].id
    }

    #[test]
    fn opens_where_asked() {
        use Target::*;
        let mut w = Workspace::default();
        assert_eq!(w.active_tab(), None);
        assert!(w.open(PDF, Focused, false).new_pane);
        let two = w.open(PDF2, Focused, false);
        assert_eq!((two.pane, two.new_pane, two.reused), (0, false, false));
        assert_eq!(show(&w), "[p1 p2*]");
        let beside = w.open(NOTE, Other, false);
        assert_eq!((beside.pane, beside.new_pane), (1, true));
        assert_eq!(show(&w), "p1 p2* | [n1*]");
        // Đã có 2 pane: mọi đích đều vào pane có sẵn
        for target in [Other, Side(super::Side::Right), Pane { index: 7, at: None }] {
            assert!(!w.open(PDF3, target, false).new_pane);
            assert!(w.panes().len() == 2);
        }
        w.focus(9);
        assert!(w.focused() < 2);
        let mut w = with(&[(PDF, Focused)]);
        assert_eq!(w.open(PDF2, Side(super::Side::Left), false).pane, 0);
        assert_eq!(show(&w), "[p2*] | p1*");
    }

    #[test]
    fn same_pdf_in_both_panes_but_note_in_one() {
        use Target::*;
        let mut w = with(&[(PDF, Focused)]);
        let first = id(&w, 0, 0);
        assert_ne!(w.open(PDF, Other, false).tab, first);
        assert_eq!(show(&w), "p1* | [p1*]");
        assert!(w.open(PDF, Focused, false).reused);
        assert_eq!(show(&w), "p1* | [p1*]");

        let mut w = with(&[(NOTE, Focused), (PDF, Other)]);
        let again = w.open(NOTE, Focused, false);
        assert_eq!(
            (again.tab, again.pane, again.reused),
            (id(&w, 0, 0), 0, true)
        );
        assert_eq!(show(&w), "[n1*] | p1*");
        // `Ctrl+Enter` khi note đang mở: chuyển tới, không mở pane thứ hai
        let mut w = with(&[(PDF, Focused), (NOTE, Focused), (PDF2, Focused)]);
        assert!(!w.open(NOTE, Other, false).new_pane);
        assert_eq!(show(&w), "[p1 n1* p2]");
        assert!(w.open(NOTE, Side(super::Side::Right), false).reused);
        assert_eq!(show(&w), "[p1 n1* p2]");
        // Kéo note từ sidebar thả vào pane kia thì dời sang
        w.open(PDF3, Other, false);
        let moved = w.open(
            NOTE,
            Pane {
                index: 1,
                at: Some(0),
            },
            false,
        );
        assert_eq!((moved.pane, moved.reused), (1, true));
        assert_eq!(show(&w), "p1 p2* | [n1* p3]");
        let mut w = with(&[(TabKind::Progress, Focused), (PDF, Other)]);
        assert!(w.open(TabKind::Progress, Focused, false).reused);
        assert_eq!(show(&w), "[tiến độ*] | p1*");
    }

    #[test]
    fn one_preview_tab_per_pane() {
        use Target::Focused;
        let mut w = with(&[(PDF, Focused)]);
        let first = w.open(PDF2, Focused, true).tab;
        w.open(NOTE, Focused, false);
        assert_eq!(show(&w), "[p1 ~p2 n1*]");
        let second = w.open(PDF3, Focused, true).tab;
        assert_ne!(first, second);
        assert_eq!(w.find(first), None);
        assert_eq!(show(&w), "[p1 ~p3* n1]");
        assert!(w.keep(second));
        assert!(!w.keep(second));
        w.open(PDF2, Focused, true);
        assert_eq!(show(&w), "[p1 p3 n1 ~p2*]");
        // Xem trước thứ đang mở sẵn thì không đổi nó thành xem trước; mở hẳn thì giữ lại
        w.open(PDF, Focused, true);
        assert_eq!(show(&w), "[p1* p3 n1 ~p2]");
        w.open(PDF2, Focused, false);
        assert_eq!(show(&w), "[p1 p3 n1 p2*]");
        // Pane mới cũng mở thử được
        let mut w = with(&[(PDF, Focused)]);
        w.open(PDF2, Target::Other, true);
        w.open(PDF3, Focused, true);
        assert_eq!(show(&w), "p1* | [~p3*]");
    }

    #[test]
    fn drags_tabs() {
        use Target::*;
        let mut w = with(&[(PDF, Focused), (PDF2, Focused), (NOTE, Focused)]);
        let p1 = id(&w, 0, 0);
        let got = w.move_tab(p1, Side(super::Side::Left)).unwrap();
        assert_eq!((got.tab, got.pane, got.new_pane), (p1, 0, true));
        assert_eq!(show(&w), "[p1*] | p2 n1*");
        // Kéo tab cuối khỏi pane thì pane đóng, chỉ số pane đích dời theo
        let got = w
            .move_tab(
                p1,
                Pane {
                    index: 1,
                    at: Some(1),
                },
            )
            .unwrap();
        assert_eq!((got.tab, got.pane, got.new_pane), (p1, 0, false));
        assert_eq!(show(&w), "[p2 p1* n1]");
        // Đổi chỗ trong cùng dải: `at` là khe trong dải đang hiện
        for (at, want) in [
            (3, "[p2 n1 p1*]"),
            (0, "[p1* p2 n1]"),
            (0, "[p1* p2 n1]"),
            (1, "[p1* p2 n1]"),
            (2, "[p2 p1* n1]"),
            (99, "[p2 n1 p1*]"),
        ] {
            w.move_tab(
                p1,
                Pane {
                    index: 0,
                    at: Some(at),
                },
            )
            .unwrap();
            assert_eq!(show(&w), want);
        }
        // Pane đích đã có PDF đó: còn một tab
        w.open(PDF, Other, false);
        w.open(PDF3, Focused, false);
        let got = w.move_tab(p1, Other).unwrap();
        assert!(got.reused && got.tab != p1);
        assert_eq!(show(&w), "p2 n1* | [p1* p3]");
        assert_eq!(w.move_tab(p1, Other), None);
    }

    #[test]
    fn dragging_the_only_tab_to_an_edge() {
        let mut w = with(&[(NOTE, Target::Focused)]);
        assert_eq!(w.move_tab(id(&w, 0, 0), Target::Side(Side::Right)), None);
        let mut w = with(&[(PDF, Target::Focused)]);
        let old = id(&w, 0, 0);
        let got = w.move_tab(old, Target::Side(Side::Left)).unwrap();
        assert!(got.new_pane && got.tab != old);
        assert_eq!(show(&w), "[p1*] | p1*");
    }

    #[test]
    fn closing() {
        use Target::*;
        let mut w = with(&[(PDF, Focused), (PDF2, Focused), (PDF3, Focused)]);
        w.activate(id(&w, 0, 0));
        w.close(id(&w, 0, 0));
        // Về tab dùng gần nhất, không phải tab kề bên
        assert_eq!(show(&w), "[p2 p3*]");
        w.open(PDF2, Side(super::Side::Left), false);
        assert_eq!(show(&w), "[p2*] | p2 p3*");
        assert!(w.close(id(&w, 0, 0)).is_some());
        assert_eq!(show(&w), "[p2 p3*]");
        w.open(PDF2, Other, false);
        w.open(NOTE, Focused, false);
        assert_eq!(w.close_kind(PDF2).len(), 2);
        assert_eq!(show(&w), "p3* | [n1*]");
        w.close_kind(NOTE);
        assert_eq!(show(&w), "[p3*]");
        w.close_kind(PDF3);
        assert_eq!(show(&w), "");
        assert_eq!(w.close(TabId(0)), None);
        assert!(!w.activate(TabId(0)) && !w.keep(TabId(0)));
    }

    #[test]
    fn toggles_split() {
        use Target::*;
        let mut w = Workspace::default();
        assert_eq!(w.toggle_split(), None);
        w.open(NOTE, Focused, false);
        assert_eq!(w.toggle_split(), None);
        w.open(PDF, Focused, false);
        w.open(PDF2, Focused, false);
        assert!(w.toggle_split().unwrap().new_pane);
        assert_eq!(show(&w), "n1 p2* | [p1*]");
        w.open(PDF2, Focused, true);
        w.focus(0);
        w.open(PDF3, Focused, true);
        assert_eq!(show(&w), "[n1 p2 ~p3*] | p1 ~p2*");
        assert_eq!(w.toggle_split(), None);
        assert_eq!(show(&w), "[n1 p2 ~p3* p1]");
        let mut w = with(&[(PDF, Focused)]);
        assert!(w.toggle_split().unwrap().new_pane);
        assert_eq!(show(&w), "p1* | [p1*]");
    }

    #[test]
    fn cycles_between_the_two_latest() {
        use Target::Focused;
        let mut w = with(&[(PDF, Focused)]);
        assert_eq!(w.cycle_recent(), None);
        w.open(PDF2, Focused, false);
        w.open(PDF3, Focused, false);
        w.cycle_recent();
        assert_eq!(show(&w), "[p1 p2* p3]");
        w.cycle_recent();
        assert_eq!(show(&w), "[p1 p2 p3*]");
    }

    #[test]
    fn repairs_saved_layouts() {
        // Ba pane, note lặp, tab xem trước lặp, TabId lặp, active và focus ngoài khoảng
        let json = r#"{"panes":[
            {"tabs":[],"active":3,"recent":[9]},
            {"tabs":[{"id":1,"kind":{"kind":"note","id":1},"preview":true},
                     {"id":1,"kind":{"kind":"pdf","id":2},"preview":true},
                     {"id":2,"kind":{"kind":"pdf","id":2},"preview":false}],"active":2},
            {"tabs":[{"id":5,"kind":{"kind":"note","id":1},"preview":false},
                     {"id":18446744073709551615,"kind":{"kind":"progress"},"preview":false}],"active":8,"recent":[5,5]}
            ],"focused":70}"#;
        let w: Workspace = serde_json::from_str(json).unwrap();
        assert_eq!(show(&w), "[~n1 p2* tiến độ]");
        assert_eq!(show(&serde_json::from_str("{}").unwrap()), "");

        let w = with(&[
            (PDF, Target::Focused),
            (NOTE, Target::Other),
            (PDF2, Target::Focused),
        ]);
        let back: Workspace = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(back, w);
    }

    fn kind() -> impl Strategy<Value = TabKind> {
        prop_oneof![
            4 => (0i64..4).prop_map(|i| TabKind::Pdf(DocId(i))),
            3 => (0i64..3).prop_map(|i| TabKind::Note(NoteId(i))),
            1 => Just(TabKind::Progress),
        ]
    }

    fn target() -> impl Strategy<Value = Target> {
        prop_oneof![
            Just(Target::Focused),
            Just(Target::Other),
            Just(Target::Side(Side::Left)),
            Just(Target::Side(Side::Right)),
            (0usize..4, proptest::option::of(0usize..6))
                .prop_map(|(index, at)| Target::Pane { index, at }),
        ]
    }

    #[derive(Clone, Debug)]
    enum Op {
        Open(TabKind, Target, bool),
        Move(usize, Target),
        Focus(usize),
        Activate(usize),
        Keep(usize),
        Close(usize),
        CloseKind(TabKind),
        Toggle,
        Cycle,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            6 => (kind(), target(), any::<bool>()).prop_map(|(k, t, p)| Op::Open(k, t, p)),
            4 => (0usize..12, target()).prop_map(|(i, t)| Op::Move(i, t)),
            1 => (0usize..4).prop_map(Op::Focus),
            1 => (0usize..12).prop_map(Op::Activate),
            1 => (0usize..12).prop_map(Op::Keep),
            2 => (0usize..12).prop_map(Op::Close),
            1 => kind().prop_map(Op::CloseKind),
            1 => Just(Op::Toggle),
            1 => Just(Op::Cycle),
        ]
    }

    proptest! {
        /// N8: không chuỗi thao tác nào ra pane thứ ba hay phá bất biến.
        #[test]
        fn any_operations_keep_the_invariants(ops in proptest::collection::vec(op(), 0..60)) {
            let mut w = Workspace::default();
            for op in ops {
                let before = w.clone();
                let tabs: Vec<Tab> = w.panes().iter().flat_map(|p| p.tabs.clone()).collect();
                // Số vượt quá danh sách là một TabId không tồn tại
                let nth = |i: usize| tabs.get(i).map_or(TabId(u64::MAX), |t| t.id);
                match op.clone() {
                    Op::Open(kind, target, preview) => {
                        let got = w.open(kind, target, preview);
                        prop_assert_eq!(w.active_tab().map(|t| (t.id, t.kind)), Some((got.tab, kind)));
                        prop_assert_eq!(w.focused(), got.pane);
                        prop_assert_eq!(got.new_pane, w.panes().len() > before.panes().len());
                        prop_assert_eq!(got.reused, tabs.iter().any(|t| t.id == got.tab));
                        // Chỉ tab xem trước cũ được phép biến mất
                        for t in tabs {
                            prop_assert!(w.find(t.id).is_some() || (t.preview && preview), "{:?}", t);
                        }
                    }
                    Op::Move(i, target) => {
                        let got = w.move_tab(nth(i), target);
                        if let Some(got) = got {
                            prop_assert_eq!(w.active_tab().map(|t| t.id), Some(got.tab));
                            prop_assert_eq!(w.focused(), got.pane);
                            for t in &tabs {
                                prop_assert!(w.find_kind(t.kind).is_some());
                            }
                        } else {
                            prop_assert_eq!(&w, &before);
                        }
                    }
                    Op::Focus(i) => w.focus(i),
                    Op::Activate(i) => {
                        let ok = w.activate(nth(i));
                        prop_assert_eq!(ok, i < tabs.len());
                    }
                    Op::Keep(i) => {
                        w.keep(nth(i));
                    }
                    Op::Close(i) => {
                        prop_assert_eq!(w.close(nth(i)), tabs.get(i).copied());
                        prop_assert_eq!(w.find(nth(i)), None);
                    }
                    Op::CloseKind(kind) => {
                        let n = w.close_kind(kind).len();
                        prop_assert_eq!(n, tabs.iter().filter(|t| t.kind == kind).count());
                    }
                    Op::Toggle => {
                        w.toggle_split();
                        for t in &tabs {
                            prop_assert!(w.find_kind(t.kind).is_some());
                        }
                    }
                    Op::Cycle => {
                        w.cycle_recent();
                    }
                }
                if let Err(e) = check(&w) {
                    prop_assert!(false, "sau {:?}: {}", op, e);
                }
                prop_assert_eq!(&w.clone().repair(), &w);
            }
        }

        #[test]
        fn repair_accepts_anything(
            panes in proptest::collection::vec(
                (proptest::collection::vec((0u64..6, kind(), any::<bool>()), 0..6), 0usize..8,
                 proptest::collection::vec(0u64..8, 0..6)), 0..4),
            focused in 0usize..5, next_tab in prop_oneof![0u64..9, Just(u64::MAX)], big in any::<bool>(),
        ) {
            let panes = panes.into_iter().map(|(tabs, active, recent)| Pane {
                tabs: tabs.into_iter().map(|(id, kind, preview)| {
                    Tab { id: TabId(if big && id == 5 { u64::MAX } else { id }), kind, preview }
                }).collect(),
                active,
                recent: recent.into_iter().map(TabId).collect(),
            }).collect();
            let w = Workspace::from(SavedWorkspace { panes, focused, next_tab });
            if let Err(e) = check(&w) {
                prop_assert!(false, "{}", e);
            }
            prop_assert_eq!(&w.clone().repair(), &w);
        }

        #[test]
        fn sort_keys_stay_ordered(spots in proptest::collection::vec(any::<proptest::sample::Index>(), 1..200)) {
            let mut keys: Vec<String> = Vec::new();
            for spot in spots {
                let at = spot.index(keys.len() + 1);
                let before = at.checked_sub(1).map(|i| keys[i].as_str());
                let key = sort_key_between(before, keys.get(at).map(String::as_str));
                keys.insert(at, key);
                prop_assert!(keys.is_sorted_by(|a, b| a < b), "{:?}", keys);
            }
            prop_assert!(keys.iter().all(|k| split_key(k).is_some()));
        }

        #[test]
        fn foreign_sort_keys(a in "[!-~]{0,5}", b in "[!-~]{0,5}") {
            let (a, b) = if a < b { (a, b) } else { (b, a) };
            let key = sort_key_between(Some(&a), Some(&b));
            // Không có chuỗi nào giữa "x" và "x!" trong bảng chữ in được.
            let gap = a == b || b.strip_prefix(a.as_str()).is_some_and(|r| r.chars().all(|c| c == '!'));
            prop_assert!(key > a, "{} {} {}", a, key, b);
            prop_assert!(gap || key < b, "{} {} {}", a, key, b);
        }
    }

    #[test]
    fn sort_keys_grow_slowly() {
        let mut key = sort_key_between(None, None);
        for i in 0..100_000 {
            let next = sort_key_between(Some(&key), None);
            assert!(next > key, "{i}: {key} {next}");
            key = next;
        }
        assert!(key.len() <= 5, "{key}");
        let mut key = sort_key_between(None, None);
        for _ in 0..100_000 {
            let next = sort_key_between(None, Some(&key));
            assert!(next < key);
            key = next;
        }
        assert!(key.len() <= 5, "{key}");
        // Chèn mãi vào một khe: khoảng 6 lần chèn dài thêm một ký tự
        for (mut low, mut high, up) in [
            ("a0".to_owned(), "a1".to_owned(), true),
            ("a0".to_owned(), "a1".to_owned(), false),
        ] {
            for _ in 0..600 {
                let mid = sort_key_between(Some(&low), Some(&high));
                assert!(low < mid && mid < high, "{low} {mid} {high}");
                *(if up { &mut low } else { &mut high }) = mid;
            }
            assert!(low.len().max(high.len()) <= 125);
        }
    }

    #[test]
    fn sort_keys_at_the_ends() {
        let last_int = format!("z{}", "z".repeat(26));
        let first_int = format!("{}1", &LOWEST_INT[..26]);
        for (a, b) in [
            (None, Some(first_int.as_str())),
            (Some(last_int.as_str()), None),
            (Some("Zz"), Some("a0")),
            (Some("az"), Some("b00")),
            (Some("Yzz"), Some("Z0")),
            (Some("a0V"), Some("a1")),
            (Some("a0"), Some("a01")),
            (Some("a0z"), Some("a1")),
        ] {
            let mut high = b.map(str::to_owned);
            for _ in 0..50 {
                let key = sort_key_between(a, high.as_deref());
                assert!(a.is_none_or(|a| a < key.as_str()), "{a:?} {key}");
                assert!(high.as_ref().is_none_or(|b| key < *b), "{key} {high:?}");
                assert!(split_key(&key).is_some(), "{key}");
                high = Some(key);
            }
        }
        // Dữ liệu hỏng: hai khóa trùng nhau hoặc ngược thứ tự
        assert!(sort_key_between(Some("a5"), Some("a5")).as_str() > "a5");
        assert!(sort_key_between(Some("a5"), Some("a1")).as_str() > "a5");
    }
}
