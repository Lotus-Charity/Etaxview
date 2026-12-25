//! Chạy các hàm JavaScript nhúng trong mẫu của cơ quan thuế (msxsl:script) bằng QuickJS.
use crate::xml::Kind;
use crate::xpath::{NodeRef, Value};
use rquickjs::{Context, Ctx, Function, Runtime, Value as Jv};
use std::cell::RefCell;
use std::collections::HashMap;

/// Giả lập phần DOM của MSXML mà các mẫu dùng: nextNode, childNodes, hasChildNodes, nodeValue.
const SHIM: &str = r#"
var __cache = {};
function __Node(d){ this.nodeType=d[0]; this.nodeName=d[1]; this.baseName=d[1]; this.nodeValue=d[2]; this.text=d[3]; this.nodeTypedValue=d[3];
  this.childNodes=__list(d[4]||[]); this.firstChild=this.childNodes[0]||null; this.lastChild=this.childNodes[this.childNodes.length-1]||null; }
__Node.prototype.hasChildNodes=function(){return this.childNodes.length>0;};
function __list(a){ var r=[]; for(var i=0;i<a.length;i++) r.push(new __Node(a[i])); r.__i=0;
  r.nextNode=function(){ return this.__i<this.length ? this[this.__i++] : null; };
  r.reset=function(){ this.__i=0; }; r.item=function(i){ return this[i]||null; }; return r; }
function __call(name, json){ var a=JSON.parse(json); for(var i=0;i<a.length;i++) if(a[i]&&a[i].__n) a[i]=__list(a[i].__n);
  var f=(0,eval)(name); var r=f.apply(null,a);
  if(r===null||r===undefined) return ''; if(typeof r==='number'||typeof r==='boolean') return r; return String(r); }
"#;

pub struct Js {
    ctx: Context,
    _rt: Runtime,
    memo: RefCell<HashMap<(String, String), Result<Value, String>>>,
}

fn node_json(n: &NodeRef, depth: u32) -> serde_json::Value {
    let x = n.n();
    let ty = match x.kind {
        Kind::Element => 1,
        Kind::Attr => 2,
        Kind::Text => 3,
        Kind::Pi => 7,
        Kind::Comment => 8,
        Kind::Root => 9,
    };
    let val = if matches!(x.kind, Kind::Element | Kind::Root) { serde_json::Value::Null } else { x.value.clone().into() };
    let mut kids: Vec<serde_json::Value> = vec![];
    if x.kind == Kind::Attr && !x.value.is_empty() {
        kids.push(serde_json::json!([3, "#text", x.value, x.value, []]));
    } else if depth < 6 {
        kids = x.children.iter().map(|&c| node_json(&NodeRef { doc: n.doc.clone(), id: c }, depth + 1)).collect();
    }
    serde_json::json!([ty, n.doc.qname(n.id), val, n.text(), kids])
}

impl Js {
    pub fn new(scripts: &[String]) -> Result<Js, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_memory_limit(256 << 20);
        rt.set_max_stack_size(4 << 20);
        // Mẫu là dữ liệu ngoài: không để vòng lặp hỏng làm treo ứng dụng.
        let start = std::time::Instant::now();
        rt.set_interrupt_handler(Some(Box::new(move || start.elapsed().as_secs() > 60)));
        let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
        let run = |s: &str| -> Result<(), String> {
            ctx.with(|c| {
                let mut o = rquickjs::context::EvalOptions::default();
                o.strict = false;
                c.eval_with_options::<(), _>(s, o).map_err(|e| err(&c, e))
            })
        };
        run(SHIM)?;
        for s in scripts {
            run(s)?;
        }
        Ok(Js { ctx, _rt: rt, memo: Default::default() })
    }

    pub fn has(&self, name: &str) -> bool {
        self.ctx.with(|c| c.globals().get::<_, Jv>(name).map(|v| v.is_function()).unwrap_or(false))
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Value, String> {
        let a: Vec<serde_json::Value> = args
            .iter()
            .map(|v| match v {
                Value::Num(n) => serde_json::json!(n),
                Value::Bool(b) => serde_json::json!(b),
                Value::Str(s) => serde_json::json!(s),
                v => serde_json::json!({"__n": v.nodes().iter().map(|n| node_json(n, 0)).collect::<Vec<_>>()}),
            })
            .collect();
        let key = (name.to_string(), serde_json::Value::Array(a).to_string());
        if let Some(r) = self.memo.borrow().get(&key) {
            return r.clone();
        }
        let r = self.ctx.with(|c| -> Result<Value, String> {
            let f: Function = c.globals().get("__call").map_err(|e| err(&c, e))?;
            let v: Jv = f.call((name, key.1.as_str())).map_err(|e| err(&c, e))?;
            Ok(if let Some(b) = v.as_bool() {
                Value::Bool(b)
            } else if let Some(n) = v.as_number() {
                Value::Num(n)
            } else {
                Value::Str(v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_default())
            })
        });
        self.memo.borrow_mut().insert(key, r.clone());
        r
    }
}

fn err(c: &Ctx, e: rquickjs::Error) -> String {
    if e.is_exception() {
        let x = c.catch();
        if let Some(m) = x.as_exception().and_then(|x| x.message()) {
            return m;
        }
    }
    e.to_string()
}
