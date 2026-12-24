use pdfium_render::prelude::*; use rusqlite::*; use std::time::Instant; use unicode_normalization::*;
use tantivy::{schema::*,*,collector::TopDocs,query::QueryParser};
fn fold(s:&str)->String{s.nfd().filter(|c|!unicode_normalization::char::is_combining_mark(*c)).map(|c|match c{'đ'=>'d','Đ'=>'d',c=>c}).collect::<String>().to_lowercase()}
fn p(v:&mut Vec<f64>)->String{v.sort_by(|a,b|a.partial_cmp(b).unwrap());format!("p50 {:.2}ms max {:.2}ms",v[v.len()/2],v[v.len()-1])}
fn main(){
 let lib=std::env::args().nth(1).unwrap();
 let pdfium=Pdfium::new(Pdfium::bind_to_library(&lib).unwrap());
 let t=Instant::now(); let doc=pdfium.load_pdf_from_file("t.pdf",None).unwrap(); println!("open {:?}",t.elapsed());
 let t=Instant::now(); let mut nchars=0; let mut pages=vec![];
 for pg in doc.pages().iter(){let tx=pg.text().unwrap(); let mut s=String::new(); for c in tx.chars().iter(){ if let Some(u)=c.unicode_char(){s.push(u); let _=c.loose_bounds(); nchars+=1;}} pages.push(s);}
 println!("extract {} pages {} chars+bbox {:?}",pages.len(),nchars,t.elapsed());
 println!("sample {:?} NFC-ok {}",&pages[7].lines().last(),pages[7].contains("đường đi của quang hợp"));
 for w in [900,1800]{let t=Instant::now(); for i in 0..20{let _=doc.pages().get(i).unwrap().render_with_config(&PdfRenderConfig::new().set_target_width(w)).unwrap().as_raw_bytes();} println!("render w={} {:?}/page",w,t.elapsed()/20);}
 // corpus 30k pages
 let words:Vec<String>=std::fs::read_to_string("words.txt").unwrap().lines().map(|x|x.to_string()).collect();
 let mut seed=7u64; let mut r=||{seed^=seed<<13;seed^=seed>>7;seed^=seed<<17;seed as usize};
 let n=30000; let corpus:Vec<String>=(0..n).map(|i|{let mut s:Vec<String>=(0..400).map(|_|{let x=r();if x%5==0{words[r()%words.len()].clone()}else{format!("{}{}",["ba","kho","trì","nghiê","đườ","quyế","phả"][x/7%7],(x/99)%4000)}}).collect(); if i%500==0{s.push("đường quang hợp".into())} s.join(" ")}).collect();
 let _=std::fs::remove_file("f.db"); let mut c=Connection::open("f.db").unwrap(); c.execute_batch("pragma journal_mode=wal;pragma synchronous=normal;create virtual table f using fts5(body,fold,content='',tokenize=\"unicode61 remove_diacritics 0\");").unwrap();
 let t=Instant::now(); let tx=c.transaction().unwrap(); {let mut st=tx.prepare("insert into f(rowid,body,fold) values(?,?,?)").unwrap(); for (i,b) in corpus.iter().enumerate(){st.execute(params![i as i64,b.to_lowercase(),fold(b)]).unwrap();}} tx.commit().unwrap(); println!("fts5 index {} pages {:?} size {}MB",n,t.elapsed(),std::fs::metadata("f.db").unwrap().len()/1_000_000);
 for q in ["fold:\"quang hop\"","body:\"quang hợp\"","fold:\"duong quang hop\"","fold:\"du\"*","fold:nang AND fold:luong","fold:\"nghie12\"*"]{let mut v=vec![];let mut k=0;for _ in 0..15{let t=Instant::now(); let mut s=c.prepare_cached("select rowid from f where f match ? order by rank limit 50").unwrap(); k=s.query_map([q],|r|r.get::<_,i64>(0)).unwrap().count(); v.push(t.elapsed().as_secs_f64()*1e3);} println!("fts5 {q}: {k} hits {}",p(&mut v));}
 // builtin diacritics
 c.execute_batch("create virtual table g using fts5(b,tokenize=\"unicode61 remove_diacritics 2\");insert into g values('đường quang hợp');").unwrap();
 for q in ["hop","duong","đuong"]{println!("remove_diacritics2 '{q}' -> {}",c.query_row("select count(*) from g where g match ?",[q],|r|r.get::<_,i64>(0)).unwrap());}
 let _=std::fs::remove_dir_all("tv"); std::fs::create_dir("tv").unwrap(); let mut sb=Schema::builder(); let b=sb.add_text_field("body",TEXT); let f=sb.add_text_field("fold",TEXT); let id=sb.add_u64_field("id",STORED); let ix=Index::create_in_dir("tv",sb.build()).unwrap();
 let t=Instant::now(); let mut w:IndexWriter=ix.writer(100_000_000).unwrap(); for (i,x) in corpus.iter().enumerate(){let mut d=TantivyDocument::default(); d.add_text(b,x);d.add_text(f,fold(x));d.add_u64(id,i as u64); w.add_document(d).unwrap();} w.commit().unwrap(); println!("tantivy index {:?}",t.elapsed());
 let rd=ix.reader().unwrap(); let s=rd.searcher(); let qp=QueryParser::for_index(&ix,vec![f]);
 for q in ["\"quang hop\"","body:\"quang hợp\"","\"duong quang hop\"","nang AND luong"]{let qq=qp.parse_query(q).unwrap();let mut v=vec![];let mut k=0;for _ in 0..15{let t=Instant::now();k=s.search(&qq,&TopDocs::with_limit(50).order_by_score()).unwrap().len();v.push(t.elapsed().as_secs_f64()*1e3);}println!("tantivy {q}: {k} {}",p(&mut v));}
}
