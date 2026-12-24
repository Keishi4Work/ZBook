use rusqlite::Connection;
use std::path::PathBuf;
use tempfile::TempDir;
use zbook_core::{DocHash, DocId, PageIx, ProjectId};
use zbook_store::doc::{self, NewDoc};
use zbook_store::page::{self, PageContent, TextSource};
use zbook_store::{OpenReport, Paths, open_connections, project, schema};

pub const NOW: i64 = 1_798_000_000_000;

pub struct Db {
    pub user: Connection,
    pub text: Connection,
    pub report: OpenReport,
    pub paths: Paths,
    pub dir: TempDir,
}

impl Db {
    pub fn new() -> Self {
        Self::at(tempfile::tempdir().unwrap())
    }

    pub fn at(dir: TempDir) -> Self {
        let paths = Paths::new(dir.path());
        let (user, text, report) = open_connections(&paths, NOW).unwrap();
        Self {
            user,
            text,
            report,
            paths,
            dir,
        }
    }

    /// Đóng rồi mở lại như khởi động lại app.
    pub fn reopen(self) -> Self {
        Self::at(self.close())
    }

    pub fn close(self) -> TempDir {
        self.dir
    }

    pub fn reader(&self) -> Connection {
        schema::connect_read(&self.paths.text_db, &self.paths.user_db, 2048).unwrap()
    }

    pub fn project(&self, name: &str) -> ProjectId {
        let folder = self.dir.path().join("projects").join(name);
        std::fs::create_dir_all(&folder).unwrap();
        project::create(&self.user, name, &folder).unwrap().0
    }

    /// Thêm một PDF có sẵn chữ, mỗi phần tử của `pages` là một trang.
    pub fn doc(&self, project: ProjectId, name: &str, pages: &[&str]) -> DocId {
        let new = new_doc(name);
        let (id, _) = doc::add(&self.user, project, &new, NOW).unwrap();
        doc::set_opened(&self.user, id, pages.len() as u32).unwrap();
        page::begin_doc(
            &self.text,
            id,
            &new.hash,
            &vec![(595.0, 842.0); pages.len()],
        )
        .unwrap();
        for (i, t) in pages.iter().enumerate() {
            page::write_ready(&self.text, &content(id, i as u32, t)).unwrap();
        }
        id
    }
}

pub fn hash(name: &str) -> DocHash {
    DocHash(*blake3::hash(name.as_bytes()).as_bytes())
}

pub fn new_doc(name: &str) -> NewDoc {
    NewDoc {
        hash: hash(name),
        title: name.to_owned(),
        path: PathBuf::from(format!("/pdf/{name}.pdf")),
        size: 1000,
        mtime: 1,
    }
}

pub fn content(doc: DocId, page: u32, text: &str) -> PageContent {
    PageContent {
        doc,
        page: PageIx(page),
        source: TextSource::Native,
        text: text.to_owned(),
        geom: text
            .chars()
            .enumerate()
            .map(|(i, _)| [i as u16, 0, i as u16 + 1, 10])
            .collect(),
        quality: None,
    }
}

pub fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}
