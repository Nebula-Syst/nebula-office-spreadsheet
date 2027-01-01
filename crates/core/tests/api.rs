//! La interfaz entera a través de su única puerta: JSON y archivos.
use serde_json::{json, Value as J};
use sheet_core::api;

fn call(v: J) -> J { serde_json::from_str(&api::call(&v.to_string())).unwrap() }
fn ok(v: J) -> J { let r = call(v.clone()); assert!(r.get("error").is_none(), "{v} → {r}"); r }
fn new() { ok(json!({"op":"new","doc":1,"now":46387.5})); }
fn at(a: &str) -> [u32; 2] { let r = sheet_core::book::Rect::parse(a).unwrap(); [r.0, r.1] }
fn rect(a: &str) -> [u32; 4] { let r = sheet_core::book::Rect::parse(a).unwrap(); [r.0, r.1, r.2, r.3] }
fn put(a: &str, t: &str) { ok(json!({"doc":1,"cmd":"enter","s":0,"at":at(a),"text":t})); }
fn cell(s: usize, a: &str) -> J { ok(json!({"doc":1,"q":"cell","s":s,"at":at(a)})) }
fn shown(a: &str) -> String { cell(0, a)["shown"].as_str().unwrap().into() }
fn text(a: &str) -> String { cell(0, a)["text"].as_str().unwrap().into() }
fn fails(v: J) -> String { call(v.clone())["error"].as_str().unwrap_or_else(|| panic!("debía fallar: {v}")).into() }

#[test]
fn teclear_en_español() {
    new();
    for (a, t) in [("A1", "1,5"), ("A2", "=SUMA(A1;2,5)"), ("A3", "31/12/2026"), ("A4", "12,5%"), ("A5", "1.234,50 €"), ("A6", "'007"), ("A7", "=SI(A1>1;\"sí\";\"no\")"), ("A8", "=A1/0"), ("A9", "VERDADERO"), ("A10", "=BUSCARX(4;A1:A2;A1:A2)")] { put(a, t); }
    assert_eq!([shown("A1"), shown("A2"), shown("A3"), shown("A4"), shown("A5"), shown("A6"), shown("A7"), shown("A8"), shown("A9"), shown("A10")], ["1,5", "4", "31/12/2026", "12,50%", "1.234,50 €", "007", "sí", "#¡DIV/0!", "VERDADERO", "4"]);
    assert_eq!(text("A2"), "=SUMA(A1;2,5)");
    assert_eq!(text("A3"), "31/12/2026");
    assert_eq!(text("A6"), "'007");
    assert!(fails(json!({"doc":1,"cmd":"enter","s":0,"at":[0,1],"text":"=SUMA(1;;)*"})).len() > 5);
    put("B1", "=NOEXISTE(1)");
    assert_eq!(shown("B1"), "#¿NOMBRE?");
}
#[test]
fn deshacer_y_rehacer() {
    new();
    put("A1", "1"); put("A2", "=A1*2"); put("A1", "5");
    assert_eq!(shown("A2"), "10");
    ok(json!({"doc":1,"op":"undo"}));
    assert_eq!(shown("A2"), "2");
    ok(json!({"doc":1,"op":"redo"}));
    assert_eq!(shown("A2"), "10");
    // Insertar una fila encima mueve la fórmula y lo que mira.
    ok(json!({"doc":1,"cmd":"insert","s":0,"rows":true,"at":0,"n":2}));
    assert_eq!((text("A4"), shown("A4")), ("=A3*2".into(), "10".into()));
    ok(json!({"doc":1,"op":"undo"}));
    assert_eq!(text("A2"), "=A1*2");
    ok(json!({"doc":1,"cmd":"delete","s":0,"rows":true,"at":0,"n":1}));
    assert_eq!(shown("A1"), "#¡REF!");
}
#[test]
fn matrices_que_se_desbordan() {
    new();
    put("A1", "=SECUENCIA(3;2)");
    assert_eq!((shown("B3"), cell(0, "B3")["ghost"].clone()), ("6".into(), json!(true)));
    put("C1", "=SUMA(A1#)");
    assert_eq!(shown("C1"), "21");
    put("B2", "x");
    assert_eq!((shown("A1"), shown("C1")), ("#¡DESBORDAMIENTO!".into(), "#¡DESBORDAMIENTO!".into()));
    ok(json!({"doc":1,"cmd":"clear","s":0,"rects":[rect("B2")],"what":"values"}));
    assert_eq!(shown("C1"), "21");
    assert!(fails(json!({"doc":1,"cmd":"clear","s":0,"rects":[rect("B2")],"what":"values"})).contains("A1"));
}
#[test]
fn copiar_cortar_y_rellenar() {
    new();
    put("A1", "1"); put("A2", "2"); put("B1", "=A1*10");
    ok(json!({"doc":1,"cmd":"fill","s":0,"from":rect("A1:A2"),"to":rect("A1:A5")}));
    ok(json!({"doc":1,"cmd":"fill","s":0,"from":rect("B1"),"to":rect("B1:B5")}));
    assert_eq!((shown("A5"), shown("B5"), text("B5")), ("5".into(), "50".into(), "=A5*10".into()));
    let c = ok(json!({"doc":1,"q":"copy","s":0,"rect":rect("A1:B2")}));
    assert_eq!(c["text"], "1\t10\n2\t20");
    ok(json!({"doc":1,"cmd":"paste","s":0,"at":rect("D1"),"mode":"all"}));
    assert_eq!((text("E2"), shown("E2")), ("=D2*10".into(), "20".into()));
    ok(json!({"doc":1,"cmd":"paste","s":0,"at":rect("D8"),"mode":"transpose"}));
    assert_eq!((shown("E8"), shown("D9")), ("2".into(), "10".into()));
    // Cortar: quien miraba a la celda la sigue.
    put("C1", "=A1");
    ok(json!({"doc":1,"q":"copy","s":0,"rect":rect("A1"),"cut":true}));
    ok(json!({"doc":1,"cmd":"paste","s":0,"at":rect("G1"),"mode":"all"}));
    assert_eq!((text("C1"), text("B1"), shown("A1")), ("=G1".into(), "=G1*10".into(), "".into()));
    for (i, (from, want)) in [("lunes", "martes"), ("Ene", "Feb"), ("Tarea 09", "Tarea 10"), ("01/12/2026", "02/12/2026"), ("7", "7")].into_iter().enumerate() {
        let a = format!("J{}", i + 1);
        put(&a, from);
        ok(json!({"doc":1,"cmd":"fill","s":0,"from":rect(&a),"to":rect(&format!("{a}:K{}", i + 1))}));
        assert_eq!(shown(&format!("K{}", i + 1)), want);
    }
    ok(json!({"doc":1,"cmd":"pasteText","s":0,"at":at("A20"),"text":"a\t\"b\nc\"\r\n1,5\t=2+2\r\n"}));
    assert_eq!((shown("B20"), shown("A21"), shown("B21")), ("b\nc".into(), "1,5".into(), "4".into()));
}
#[test]
fn ordenar_y_filtrar() {
    new();
    ok(json!({"doc":1,"cmd":"pasteText","s":0,"at":[0,0],"text":"Nombre\tEdad\nEva\t30\nLuis\t25\nAna\t41"}));
    ok(json!({"doc":1,"cmd":"sort","s":0,"rect":rect("A1:B4"),"keys":[[1,false]],"header":null}));
    assert_eq!([shown("A1"), shown("A2"), shown("A3"), shown("A4")], ["Nombre", "Luis", "Eva", "Ana"]);
    ok(json!({"doc":1,"cmd":"filter","s":0,"rect":rect("A1")}));
    ok(json!({"doc":1,"cmd":"filterSet","s":0,"col":0,"allow":["Eva","Ana"]}));
    put("D1", "=SUBTOTALES(9;B2:B4)");
    assert_eq!(shown("D1"), "71");
    let v = ok(json!({"doc":1,"q":"filterValues","s":0,"col":0}));
    assert_eq!(v, json!([["Ana",1,true],["Eva",1,true],["Luis",1,false]]));
    ok(json!({"doc":1,"cmd":"filter","s":0,"rect":null}));
    assert_eq!(shown("D1"), "96");
}
#[test]
fn hojas_y_nombres() {
    new();
    put("A1", "7");
    ok(json!({"doc":1,"cmd":"sheetAdd","at":1}));
    ok(json!({"doc":1,"cmd":"enter","s":1,"at":[0,0],"text":"=Hoja1!A1+1"}));
    ok(json!({"doc":1,"cmd":"sheetRename","s":0,"name":"Mis datos"}));
    assert_eq!((cell(1, "A1")["text"].clone(), cell(1, "A1")["shown"].clone()), (json!("='Mis datos'!A1+1"), json!("8")));
    ok(json!({"doc":1,"cmd":"nameSet","name":"IVA","src":"0,21"}));
    put("B1", "=A1*IVA");
    assert_eq!(shown("B1"), "1,47");
    assert!(fails(json!({"doc":1,"cmd":"nameSet","name":"A1","src":"1"})).contains("celda"));
    ok(json!({"doc":1,"cmd":"sheetRemove","s":0}));
    assert_eq!(cell(0, "A1")["shown"], "#¡REF!");
    ok(json!({"doc":1,"op":"undo"}));
    assert_eq!(cell(1, "A1")["shown"], "8");
}
#[test]
fn reglas_listas_y_vista() {
    new();
    for i in 1..=5 { put(&format!("A{i}"), &i.to_string()); }
    ok(json!({"doc":1,"cmd":"ruleSet","s":0,"rule":{"ranges":[rect("A1:A5")],"kind":"cell","op":">","a":"3","style":{"fill":"#ff0000"}}}));
    ok(json!({"doc":1,"cmd":"ruleSet","s":0,"rule":{"ranges":[rect("A1:A5")],"kind":"formula","a":"=RESIDUO(A1;2)=0","style":{"bold":true}}}));
    ok(json!({"doc":1,"cmd":"ruleSet","s":0,"rule":{"ranges":[rect("A1:A5")],"kind":"scale","colors":["#000000","#ffffff"]}}));
    let v = ok(json!({"doc":1,"q":"view","s":0,"rects":[rect("A1:C9")]}));
    assert_eq!(v[3], json!([3, 0, "4", 0, "n", {"fill":"#ff0000","bold":true}]));
    assert_eq!(v[0][5]["fill"], "#000000");
    ok(json!({"doc":1,"cmd":"validSet","s":0,"rects":[rect("C1:C3")],"list":"Sí, No"}));
    assert_eq!(cell(0, "C2")["list"], json!(["Sí", "No"]));
    assert!(fails(json!({"doc":1,"cmd":"enter","s":0,"at":at("C2"),"text":"Quizá"})).contains("lista"));
}
#[test]
fn ida_y_vuelta_por_xlsx() {
    new();
    put("A1", "Mes"); put("B1", "Ventas & <cosas>");
    for i in 2..=4 { put(&format!("A{i}"), ["enero", "febrero", "marzo"][i - 2]); put(&format!("B{i}"), &format!("{},25", i * 100)); }
    put("D1", "=UNICOS(A2:A4)"); put("E1", "=LET(x;SUMA(B2:B4);x*2)"); put("F1", "31/12/2026"); put("G1", "=SUMA(SI(B2:B4>250;1;0))"); put("H1", "=D1#"); put("I1", "\u{1}raro _x0041_ ");
    put("E2", "=MAP(B2:B4;LAMBDA(v;v+1))");
    ok(json!({"doc":1,"cmd":"style","s":0,"rects":[rect("A1:B1")],"set":{"bold":true,"fill":"#0f9bb5","color":"#ffffff","size":28,"align":"center","wrap":true,"font":"Georgia"}}));
    ok(json!({"doc":1,"cmd":"style","s":0,"rects":[rect("B2:B4")],"set":{"numLocal":"#.##0,00 \"€\";[Rojo]-0,0"}}));
    ok(json!({"doc":1,"cmd":"border","s":0,"rects":[rect("A1:B4")],"sides":"all","line":"thin #112233"}));
    ok(json!({"doc":1,"cmd":"merge","s":0,"rect":rect("A6:B7"),"on":true}));
    ok(json!({"doc":1,"cmd":"freeze","s":0,"rows":1,"cols":1}));
    ok(json!({"doc":1,"cmd":"size","s":0,"rows":false,"spans":[[1,1]],"size":140}));
    ok(json!({"doc":1,"cmd":"size","s":0,"rows":true,"spans":[[0,0]],"size":40}));
    ok(json!({"doc":1,"cmd":"filter","s":0,"rect":rect("A1:B4")}));
    ok(json!({"doc":1,"cmd":"filterSet","s":0,"col":0,"allow":["enero","marzo"]}));
    ok(json!({"doc":1,"cmd":"nameSet","name":"Total","src":"SUMA(Hoja1!$B$2:$B$4)"}));
    ok(json!({"doc":1,"cmd":"validSet","s":0,"rects":[rect("K1:K5")],"list":"a,b"}));
    for r in [json!({"kind":"cell","op":"between","a":"1","b":"300","style":{"fill":"#ffcc00","bold":true}}), json!({"kind":"text","op":"contains","a":"en","style":{"color":"#ff0000"}}), json!({"kind":"scale","colors":["#ff0000","#ffff00","#00ff00"]}), json!({"kind":"bar","colors":["#0f9bb5"]}), json!({"kind":"top","op":"top","a":"2","style":{"italic":true}}), json!({"kind":"dup","style":{"fill":"#eeeeee"}}), json!({"kind":"formula","a":"=B2>1","style":{"strike":true}})] {
        let mut r = r; r["ranges"] = json!([rect("B2:B4")]);
        ok(json!({"doc":1,"cmd":"ruleSet","s":0,"rule":r}));
    }
    for k in ["column", "bar", "line", "area", "pie", "doughnut", "scatter"] { ok(json!({"doc":1,"cmd":"chartAdd","s":0,"rect":rect("A1:B4"),"kind":k,"x":300,"y":200})); }
    ok(json!({"doc":1,"cmd":"chartSet","s":0,"id":1,"set":{"title":"Ventas"}}));
    ok(json!({"doc":1,"cmd":"sheetAdd","at":1}));
    ok(json!({"doc":1,"cmd":"tabColor","s":1,"color":"#ff8800"}));
    let look = |d: u32| { let mut i = ok(json!({"doc":d,"q":"info"})); for k in ["version", "undo", "redo", "styles", "volatile"] { i.as_object_mut().unwrap().remove(k); } (i, ok(json!({"doc":d,"q":"view","s":0,"rects":[rect("A1:M20")]})), ok(json!({"doc":d,"q":"charts","s":0}))) };
    let bytes = api::save(1).unwrap();
    if let Ok(p) = std::env::var("XLSX_OUT") { std::fs::write(p, &bytes).unwrap(); }
    assert_eq!(api::open(2, &bytes, "xlsx", ""), r#"{"lost":[]}"#);
    let (a, z) = (look(1), look(2));
    assert_eq!(a.0, z.0);
    assert_eq!(a.2, z.2);
    // Los números de estilo pueden cambiar; lo que se ve, no.
    let styles = |d: u32| ok(json!({"doc":d,"q":"styles","from":0}));
    let (sa, sz) = (styles(1), styles(2));
    let plain = |v: &J, s: &J| v.as_array().unwrap().iter().map(|c| { let mut c = c.clone(); c[3] = s[c[3].as_u64().unwrap() as usize].clone(); c.to_string() }).collect::<Vec<_>>();
    assert_eq!(plain(&a.1, &sa), plain(&z.1, &sz));
    for c in ["D1", "E1", "E2", "G1", "H1", "I1", "F1"] { assert_eq!(cell(0, c)["text"], ok(json!({"doc":2,"q":"cell","s":0,"at":at(c)}))["text"], "{c}"); }
}
#[test]
fn csv() {
    ok(json!({"op":"new","doc":3,"now":46387.5}));
    assert_eq!(api::open(3, "id,precio,fecha\n007,1234.5,2026-12-31\n8,\"1,5\",=1+1\n".as_bytes(), "csv", "ventas:enero"), r#"{"lost":[]}"#);
    let v = ok(json!({"doc":3,"q":"view","s":0,"rects":[[0,0,5,5]]}));
    let t: Vec<&str> = v.as_array().unwrap().iter().map(|c| c[2].as_str().unwrap()).collect();
    assert_eq!(t, ["id", "precio", "fecha", "007", "1234,5", "31/12/2026", "8", "1,5", "=1+1"]);
    assert_eq!(ok(json!({"doc":3,"q":"csv","s":0})), "\u{feff}id;precio;fecha\r\n007;1234,5;31/12/2026\r\n8;1,5;=1+1\r\n");
}
#[test]
fn archivos_dañados() {
    for b in [&b""[..], b"PK\x03\x04nada", b"\xD0\xCF\x11\xE0xxxx", b"hola"] { assert!(api::open(4, b, "xlsx", "").contains("error")); }
    new();
    let ok = api::save(1).unwrap();
    for i in (0..ok.len()).step_by(37) { let mut x = ok.clone(); x[i] ^= 0x5a; api::open(4, &x, "xlsx", ""); }
}
#[test]
fn autosuma_salto_y_region() {
    new();
    ok(json!({"doc":1,"cmd":"pasteText","s":0,"at":[1,1],"text":"1\t2\n3\t4\n5\t6"}));
    assert_eq!(ok(json!({"doc":1,"q":"autosum","s":0,"rect":rect("B5")})), "B2:B4");
    assert_eq!(ok(json!({"doc":1,"q":"jump","s":0,"at":at("B2"),"dr":1,"dc":0})), json!(at("B4")));
    assert_eq!(ok(json!({"doc":1,"q":"jump","s":0,"at":at("B4"),"dr":1,"dc":0})), json!([1048575, 1]));
    assert_eq!(ok(json!({"doc":1,"q":"jump","s":0,"at":at("A1"),"dr":0,"dc":-1})), json!([0, 0]));
    assert_eq!(ok(json!({"doc":1,"q":"region","s":0,"at":at("C3")})), json!(rect("B2:C4")));
    let r = ok(json!({"doc":1,"q":"refs","s":0,"text":"=\"ñ😀\"&B2:C3+$A$1"}));
    assert_eq!((r[0]["a"].clone(), r[0]["rect"].clone(), r[1]["b"].clone()), (json!(7), json!(rect("B2:C3")), json!(17)));
    let c = ok(json!({"doc":1,"cmd":"replace","s":0,"find":"5","with":"50"}));
    assert_eq!(c["result"], 1);
}

#[test]
fn ordenar_no_mueve_los_totales() {
    use sheet_core::api::call;
    let go = |s: &str| { let out = call(s); assert!(!out.starts_with("{\"error"), "{s}: {out}"); out };
    go(r#"{"doc":77,"op":"new"}"#);
    for (r, c, t) in [(0, 0, "Ciudad"), (0, 1, "Ventas"), (1, 0, "a"), (1, 1, "3"), (2, 0, "b"), (2, 1, "9"), (3, 0, "c"), (3, 1, "5"), (4, 1, "=SUMA(B2:B4)")] { go(&format!(r#"{{"doc":77,"es":true,"cmd":"enter","s":0,"at":[{r},{c}],"text":"{t}"}}"#)); }
    go(r#"{"doc":77,"cmd":"sort","s":0,"rect":[0,0,4,1],"keys":[[1,true]],"header":null}"#);
    let v = go(r#"{"doc":77,"q":"csv","s":0}"#);
    assert_eq!(v.replace('\u{feff}', ""), r#""Ciudad;Ventas\r\nb;9\r\nc;5\r\na;3\r\n;17\r\n""#);
    // El gráfico tampoco dibuja el total.
    go(r#"{"doc":77,"cmd":"chartAdd","s":0,"rect":[0,0,0,0],"kind":"column","x":0,"y":0}"#);
    assert!(go(r#"{"doc":77,"q":"charts","s":0}"#).contains("[9.0,5.0,3.0]"));
}
