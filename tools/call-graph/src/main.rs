//! call-graph <function> <folder of sources>...: every function reached from one, breadth first, with what it
//! allocates, copies, locks and counts. Calls are found by name alone, so a common name reaches too much.
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use quote::ToTokens;
use syn::{spanned::Spanned, visit::{self, Visit}};
#[derive(Default, Clone)]
struct F { name: String, owner: String, file: String, line: usize, calls: Vec<(String, String, bool, bool, usize)>, costs: Vec<(&'static str, String, bool, usize)> }
#[derive(Default)]
struct V { fs: Vec<F>, cur: Vec<F>, owner: Vec<String>, file: String, looped: usize }
fn is_test(a: &[syn::Attribute]) -> bool { a.iter().any(|a| { let s = a.to_token_stream().to_string(); (s.contains("cfg") && s.contains("test") && !s.contains("not")) || s == "# [test]" }) }
fn short(t: impl ToTokens) -> String { let s = t.to_token_stream().to_string().replace(" . ", ".").replace(" :: ", "::").replace("( ", "(").replace(" )", ")").replace(" (", "(").replace("& ", "&"); s.chars().take(90).collect() }
impl V {
  fn cost(&mut self, k: &'static str, s: String, l: usize) { let lp = self.looped > 0; if let Some(f) = self.cur.last_mut() { f.costs.push((k, s, lp, l)) } }
  fn body(&mut self, name: String, line: usize, b: &syn::Block) { self.cur.push(F { name, owner: self.owner.last().cloned().unwrap_or_default(), file: self.file.clone(), line, ..Default::default() }); let l = std::mem::take(&mut self.looped); visit::visit_block(self, b); self.looped = l; let f = self.cur.pop().unwrap(); self.fs.push(f) }
}
impl<'a> Visit<'a> for V {
  fn visit_item_mod(&mut self, m: &'a syn::ItemMod) { if !is_test(&m.attrs) { visit::visit_item_mod(self, m) } }
  fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) { if is_test(&i.attrs) { return } let n = match &*i.self_ty { syn::Type::Path(p) => p.path.segments.last().unwrap().ident.to_string(), t => short(t) }; self.owner.push(n); visit::visit_item_impl(self, i); self.owner.pop(); }
  fn visit_item_trait(&mut self, i: &'a syn::ItemTrait) { self.owner.push(i.ident.to_string()); visit::visit_item_trait(self, i); self.owner.pop(); }
  fn visit_item_fn(&mut self, i: &'a syn::ItemFn) { if !is_test(&i.attrs) { self.owner.push(String::new()); self.body(i.sig.ident.to_string(), i.span().start().line, &i.block); self.owner.pop(); } }
  fn visit_impl_item_fn(&mut self, i: &'a syn::ImplItemFn) { if !is_test(&i.attrs) { self.body(i.sig.ident.to_string(), i.sig.span().start().line, &i.block) } }
  fn visit_trait_item_fn(&mut self, i: &'a syn::TraitItemFn) { if let Some(b) = &i.default { self.body(i.sig.ident.to_string(), i.sig.span().start().line, b) } }
  fn visit_expr_for_loop(&mut self, i: &'a syn::ExprForLoop) { self.visit_expr(&i.expr); self.looped += 1; self.visit_block(&i.body); self.looped -= 1 }
  fn visit_expr_while(&mut self, i: &'a syn::ExprWhile) { self.looped += 1; visit::visit_expr_while(self, i); self.looped -= 1 }
  fn visit_expr_loop(&mut self, i: &'a syn::ExprLoop) { self.looped += 1; visit::visit_expr_loop(self, i); self.looped -= 1 }
  fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
    let line = c.span().start().line;
    match &*c.func {
      syn::Expr::Path(p) => { let g: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect(); let n = g.last().unwrap().clone(); let o = if g.len() > 1 { g[g.len() - 2].clone() } else { String::new() };
        if (o == "Vec" && n == "with_capacity") || (o == "Box" || o == "Arc" || o == "Rc") && n == "new" { self.cost("alloc", short(c), line) } else if o == "Vec" && n == "new" { self.cost("alloc?", short(c), line) }
        if n.chars().next().unwrap().is_lowercase() { let lp = self.looped > 0; if let Some(f) = self.cur.last_mut() { f.calls.push((n, o, false, lp, line)) } } }
      f => { let s = short(f); self.cost("through a pointer", s, line) } }
    visit::visit_expr_call(self, c)
  }
  fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
    let n = c.method.to_string(); let line = c.method.span().start().line; let r = short(&c.receiver);
    let k = match n.as_str() { "clone" | "cloned" => "copy/count", "to_vec" | "collect" | "to_string" | "to_owned" | "into_boxed_slice" => "alloc", "lock" | "try_lock" => "lock", "read" | "write" if c.args.is_empty() => "lock", "with_borrow" | "with_borrow_mut" | "with" => "thread local", "fetch_add" | "fetch_sub" | "fetch_or" | "swap" | "compare_exchange" => "atomic", "load" | "store" => "atomic load", "extend_from_slice" | "copy_from_slice" => "bytes copied", _ => "" };
    if !k.is_empty() { self.cost(k, format!("{r}.{n}"), line) }
    let o = if r == "self" { "self".into() } else { r }; let lp = self.looped > 0; if let Some(f) = self.cur.last_mut() { f.calls.push((n, o, true, lp, line)) }
    visit::visit_expr_method_call(self, c)
  }
  fn visit_macro(&mut self, m: &'a syn::Macro) { let n = m.path.segments.last().unwrap().ident.to_string(); let l = m.span().start().line; if n == "vec" || n == "format" { self.cost("alloc", format!("{n}!"), l) } if let Ok(a) = m.parse_body_with(syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated) { for e in &a { let s: &syn::Expr = e; let mut inner = V { cur: vec![F::default()], looped: self.looped, ..Default::default() }; syn::visit::visit_expr(&mut inner, unsafe { &*(s as *const _) }); let g = inner.cur.pop().unwrap(); if let Some(f) = self.cur.last_mut() { f.calls.extend(g.calls); f.costs.extend(g.costs) } } } }
}
fn main() {
  let a: Vec<String> = std::env::args().skip(1).collect(); let root = &a[0]; let mut v = V::default();
  for d in &a[1..] { for e in walkdir::WalkDir::new(d).into_iter().flatten() { let p = e.path(); let s = p.display().to_string(); if !s.ends_with(".rs") || s.contains("/tests") || s.contains("made_up") || s.contains("/bin/") { continue } if let Ok(f) = syn::parse_file(&std::fs::read_to_string(p).unwrap()) { v.file = s; v.visit_file(&f) } else { eprintln!("not parsed {s}") } } }
  let mut by: HashMap<&str, Vec<usize>> = HashMap::new(); for (i, f) in v.fs.iter().enumerate() { by.entry(&f.name).or_default().push(i) }
  let common: HashSet<&str> = "get len push iter map new default clone is_empty insert remove contains take write read set next find filter lock unwrap expect ok_or entry extend index name count finish with as_ref cast add get_mut keys values all any min max kind raw id fill drain clear retain load store swap drop from into eq fmt start end begin of".split(' ').collect();
  let find = |f: &F, n: &str, o: &str, m: bool| -> Vec<usize> { let Some(c) = by.get(n) else { return vec![] };
    let own: Vec<usize> = c.iter().copied().filter(|i| if o == "self" || o == "Self" { v.fs[*i].owner == f.owner } else { !m && !o.is_empty() && v.fs[*i].owner == o }).collect(); if !own.is_empty() { return own }
    if m { if common.contains(n) { vec![] } else { c.iter().copied().filter(|i| !v.fs[*i].owner.is_empty()).collect() } }
    else { let free: Vec<usize> = c.iter().copied().filter(|i| v.fs[*i].owner.is_empty()).collect(); let same: Vec<usize> = free.iter().copied().filter(|i| v.fs[*i].file == f.file).collect(); if !same.is_empty() { return same } let near: Vec<usize> = free.iter().copied().filter(|i| !o.is_empty() && v.fs[*i].file.contains(o)).collect(); if !near.is_empty() { near } else if common.contains(n) { vec![] } else { free } } };
  let start = v.fs.iter().position(|f| f.name == *root).expect("root"); let mut depth = BTreeMap::new(); depth.insert(start, 0); let mut q = VecDeque::from([start]); let mut into: HashMap<usize, Vec<(usize, usize, bool)>> = HashMap::new();
  while let Some(i) = q.pop_front() { let f = &v.fs[i]; let d = depth[&i]; for (n, o, m, lp, l) in &f.calls { for j in find(f, n, o, *m) { into.entry(j).or_default().push((i, *l, *lp)); if !depth.contains_key(&j) { depth.insert(j, d + 1); q.push_back(j) } } } }
  let sh = |s: &str| s.rsplit("graphics-layer/").next().unwrap().replace("xbox-host/", "HOST ").to_string();
  let mut o: Vec<_> = depth.iter().collect(); o.sort_by_key(|(i, d)| (**d, v.fs[**i].file.clone(), v.fs[**i].line));
  println!("{} functions read, {} reached from {root}", v.fs.len(), o.len());
  let mut tot: BTreeMap<&str, usize> = BTreeMap::new();
  for (i, d) in o { let f = &v.fs[*i]; for c in &f.costs { *tot.entry(c.0).or_default() += 1 } if f.costs.is_empty() && into.get(i).map_or(0, |x| x.len()) < 2 { continue }
    let from: Vec<String> = into.get(i).map(|x| x.iter().map(|(j, l, lp)| format!("{}:{l}{}", v.fs[*j].name, if *lp { "*" } else { "" })).collect()).unwrap_or_default();
    println!("{d} {}::{}  {}:{}  <- {}", f.owner, f.name, sh(&f.file), f.line, from.join(" ")); for (k, s, lp, l) in &f.costs { println!("      {k}{} {l}: {s}", if *lp { " IN A LOOP" } else { "" }) } }
  println!("{tot:?}");
}
