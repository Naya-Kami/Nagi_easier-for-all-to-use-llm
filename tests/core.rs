use nagi::execute;
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
static COUNTER: AtomicUsize = AtomicUsize::new(0);
struct App(PathBuf);
fn app() -> App {
    let path = std::env::temp_dir().join(format!(
        "nagi-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    App(path)
}
impl Drop for App {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
impl App {
    fn run(&self, cmd: Value) -> Value {
        execute(&self.0, cmd).unwrap()
    }
    fn send(&self, n: u32, text: &str) -> Value {
        self.run(json!({"op":"send","time":n,"id":id(n),"text":text}))
    }
    fn finish(&self, n: u32, text: &str) -> Value {
        self.run(json!({"op":"finish","id":id(n),"reply":text,"status":"done"}))
    }
}
#[test]
fn rename_keeps_model_storage_selection_and_conversation() {
    let a = app();
    for (key, kind, original) in [
        (32, "chat", "first.gguf"),
        (33, "image", "second.safetensors"),
    ] {
        let model = id(key);
        a.run(
            json!({"op":"register","type":kind,"id":model,"name":original,
            "size":3,"fileName":original,"newChat":true}),
        );
        let path = a.0.join(format!("{model}.model"));
        fs::write(&path, b"123").unwrap();
        a.send(key + 10, "test");
        a.finish(key + 10, "ok");
        let saved = a.run(json!({"op":"load"}));
        for invalid in [" ", "A\nB", "qWEN3 0.6B", &"あ".repeat(61)] {
            assert!(execute(&a.0, json!({"op":"renameModel","id":model,"name":invalid})).is_err());
        }
        let name = format!("{kind}用 🕊");
        a.run(json!({"op":"renameModel","id":model,"name":format!(" {name} ")}));
        let loaded = a.run(json!({"op":"load"}));
        assert_eq!(loaded["active"], model);
        assert_eq!(loaded["chat"], saved["chat"]);
        let m = loaded["models"].as_array().unwrap().last().unwrap();
        assert_eq!(m["id"], model);
        assert_eq!(m["name"], name);
        assert_eq!(m["fileName"], original);
        assert_eq!(fs::read(&path).unwrap(), b"123");
        assert_eq!(a.run(json!({"op":"open","id":id(key+10)}))["active"], model);
    }
    a.run(json!({"op":"renameModel","id":"qwen","name":"短い会話"}));
    let menu = a.run(json!({"op":"menu"}));
    assert_eq!(menu["models"][0]["name"], "短い会話");
    assert_eq!(menu["active"], id(33));
    assert!(execute(
        &a.0,
        json!({"op":"renameModel","id":id(32),"name":"IMAGE用 🕊"})
    )
    .is_err());
}
#[test]
fn multi_turn_restart_and_failure() {
    let a = app();
    let input = "京都から出発🌸";
    assert_eq!(a.send(1, input)["job"]["turns"], json!([input]));
    a.finish(1, "はい");
    assert_eq!(
        a.send(2, "次は？")["job"]["turns"],
        json!([input, "はい", "次は？"])
    );
    a.run(json!({"op":"finish","id":id(2),"reason":"中断"}));
    assert_eq!(
        a.send(3, "再開")["job"]["turns"],
        json!([input, "はい", "再開"])
    );
    a.finish(3, "返答");
    let loaded = a.run(json!({"op":"load"}));
    assert_eq!(loaded["chat"]["entries"][2]["reply"], "返答");
    assert!(loaded["chat"]["entries"][1]["error"].as_bool().unwrap());
}
#[test]
fn pagination_rename_search_delete() {
    let a = app();
    for n in 1..=43 {
        a.run(json!({"op":"new"}));
        a.send(n, &format!("散歩{n}"));
        a.finish(n, "回答");
    }
    for (start, len) in [(0, 20), (20, 20), (23, 20), (40, 3)] {
        let v = a.run(json!({"op":"history","start":start}));
        assert_eq!(v["rows"].as_array().unwrap().len(), len);
        assert_eq!(v["more"], start + 20 < 43);
        assert_eq!(v["rows"][0]["id"], id(43 - start));
    }
    assert_eq!(
        a.run(json!({"op":"history","start":43})),
        json!({"rows":[], "more":false})
    );
    a.run(json!({"op":"rename","id":id(7),"name":"新しい名前 Kyoto"}));
    let v = a.run(json!({"op":"history","query":"kyoto"}));
    assert_eq!(v["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v["rows"][0]["id"], id(7));
    assert_eq!(
        a.run(json!({"op":"open","id":id(7)}))["chat"]["entries"][0]["text"],
        "散歩7"
    );
    assert_eq!(
        a.run(json!({"op":"remove","id":id(7)}))["chat"],
        Value::Null
    );
    assert!(execute(&a.0, json!({"op":"open","id":id(7)})).is_err());
}
#[test]
fn model_boundaries_and_cleanup() {
    let a = app();
    a.send(1, "会話内容");
    a.finish(1, "回答");
    a.run(json!({"op":"register","name":"画像","type":"image","id":id(8),"size":100}));
    let model = a.0.join(format!("{}.model", id(8)));
    fs::write(&model, "data").unwrap();
    a.run(json!({"op":"settings","resolution":256,"budget":512,"compute":"integrated","highPerformance":true}));
    let v = a.send(2, "sunrise");
    assert_eq!(v["job"]["compute"], "integrated");
    assert_eq!(v["job"]["highPerformance"], true);
    assert_eq!(v["job"]["turns"], json!(["sunrise"]));
    assert_eq!(v["job"]["image"], true);
    let image = a.0.join(format!("{}.img", id(2)));
    fs::write(&image, "data").unwrap();
    a.finish(2, "");
    // Deleting the last image model must not send the next prompt as chat.
    assert_eq!(a.run(json!({"op":"forget","id":id(8)}))["active"], "");
    assert!(execute(&a.0, json!({"op":"send","id":id(3),"text":"sunset"})).is_err());
    a.run(json!({"op":"select","id":"qwen"}));
    assert!(!model.exists());
    assert!(image.exists());
    assert_eq!(a.send(3, "別の会話")["job"]["turns"], json!(["別の会話"]));
    a.run(json!({"op":"remove","id":id(1)}));
    assert!(!image.exists());
}
#[test]
fn compute_preference() {
    let a = app();
    assert_eq!(a.run(json!({"op":"load"}))["compute"], "auto");
    assert_eq!(a.run(json!({"op":"load"}))["highPerformance"], false);
    assert!(execute(&a.0, json!({"op":"settings","resolution":256,"budget":512,"highPerformance":1})).is_err());
    a.run(json!({"op":"settings","resolution":256,"budget":512,"highPerformance":true}));
    for mode in ["integrated", "cpu", "auto", "discrete"] {
        let view = a.run(json!({"op":"settings","resolution":256,"budget":512,"compute":mode}));
        assert_eq!(view["compute"], mode);
    }
    for bad in [json!(null), json!(123), json!("gpu0"), json!("discrete:1:"),
                json!("cpu:1:unknown"), json!("integrated:-1:X"), json!("discrete:0:A\nB")] {
        assert!(execute(&a.0, json!({"op":"settings","resolution":256,"budget":512,"compute":bad})).is_err());
    }
    a.run(json!({"op":"settings","resolution":256,"budget":512}));
    let sent = a.send(10, "OK");
    assert_eq!(sent["job"]["compute"], "discrete");
    assert_eq!(sent["job"]["highPerformance"], true);
    a.run(json!({"op":"finish","id":id(10),"reply":"ok","status":"done"}));
    let selected = "discrete:1:GPU Test";
    a.run(json!({"op":"settings","budget":256,"resolution":256,"compute":selected,"highPerformance":false}));
    assert_eq!(a.run(json!({"op":"load"}))["compute"], selected);
    let sent = a.send(11, "OK");
    assert_eq!(sent["job"]["compute"], selected);
    assert_eq!(sent["job"]["highPerformance"], false);
}
#[test]
fn validation() {
    let a = app();
    for cmd in [
        json!({"op":"forget","id":"qwen"}),
        json!({"op":"settings","resolution":10000,"budget":7}),
        json!({"op":"send","id":"../../file","text":"text"}),
        json!({"op":"register","id":id(3),"name":"Qwen3 0.6B","type":"chat"}),
    ] {
        assert!(execute(&a.0, cmd).is_err());
    }
    a.run(json!({"op":"settings","resolution":256,"budget":1024}));
    assert_eq!(a.send(10, "OK")["job"]["budget"], 1024);
}
#[test]
fn index_does_not_contain_conversations() {
    let a = app();
    a.send(1, "短いタイトル");
    a.finish(1, "この返信は索引に保存しません");
    let index = fs::read_to_string(a.0.join("nagi.json")).unwrap();
    assert!(!index.contains("この返信"));
    a.run(json!({"op":"new"}));
    a.send(2, "次の話");
    a.finish(2, "別の回答");
    a.run(json!({"op":"rename","id":id(1),"name":"変更後"}));
    assert_eq!(
        a.run(json!({"op":"open","id":id(1)}))["chat"]["entries"][0]["reply"],
        "この返信は索引に保存しません"
    );
    a.run(json!({"op":"remove","id":id(2)}));
    assert_eq!(a.run(json!({"op":"load"}))["chat"]["name"], "変更後");
}
#[test]
fn empty_lite_install() {
    let a = app();
    let st = a.run(json!({"op":"load","lite":true}));
    assert_eq!(st["models"], json!([]));
    let v = a.run(json!({"op":"register","lite":true,"type":"chat","id":id(23),"name":"Local"}));
    assert_eq!(v["active"], id(23));
    a.send(1, "質問");
    a.finish(1, "返答");
    assert_eq!(a.run(json!({"op":"forget","id":id(23)}))["active"], "");
    assert_eq!(a.run(json!({"op":"open","id":id(1)}))["active"], "");
}
#[test]
fn oversized_text_is_not_committed() {
    let a = app();
    let cmd = json!({"op":"send","id":id(12),"text":"あ".repeat(10000)});
    assert!(execute(&a.0, cmd).is_err());
    assert!(a.run(json!({"op":"load"}))["chat"].is_null());
}

#[test]
fn legacy_menu_star_and_resume_are_non_destructive() {
    let a = app();
    a.send(1, "以前の会話");
    a.finish(1, "保存した回答");
    let body = a.0.join(format!("{}-2.json", id(1)));
    let bytes = fs::read(&body).unwrap();
    let old: Value = serde_json::from_slice(&fs::read(a.0.join("nagi.json")).unwrap()).unwrap();
    assert!(!old["chats"][0]
        .as_object()
        .unwrap()
        .contains_key("favorite"));
    let menu = a.run(json!({"op":"menu"}));
    assert!(menu["chat"].is_null());
    assert_eq!(menu["shortcuts"]["count"], 0);
    assert_eq!(menu["shortcuts"]["last"]["favorite"], false);
    assert_eq!(menu["shortcuts"]["last"]["id"], id(1));
    assert!(!menu.to_string().contains("保存した回答"));
    for _ in 0..2 {
        let saved = a.run(json!({"op":"favorite","id":id(1),"value":true}));
        assert_eq!(saved["shortcuts"]["count"], 1);
        assert_eq!(saved["item"]["favorite"], true);
        assert_eq!(saved["item"]["time"], 1);
    }
    assert_eq!(fs::read(&body).unwrap(), bytes);
    assert!(execute(&a.0, json!({"op":"favorite","id":id(7),"value":true})).is_err());
    assert!(execute(&a.0, json!({"op":"favorite","id":id(1),"value":"true"})).is_err());
    let v = a.run(json!({"op":"select","id":"qwen","newChat":true}));
    assert!(v["chat"].is_null());
    assert_eq!(v["shortcuts"]["last"]["id"], id(1));
    assert_eq!(a.send(2, "新規")["job"]["turns"], json!(["新規"]));
    a.finish(2, "新規の回答");
    let v = a.run(json!({"op":"open","id":id(1)}));
    assert_eq!(v["chat"]["favorite"], true);
    assert_eq!(v["chat"]["entries"][0]["reply"], "保存した回答");
    assert_eq!(
        a.run(json!({"op":"menu"}))["shortcuts"]["last"]["id"],
        id(1)
    );
    a.run(json!({"op":"rename","id":id(1),"name":"旅のメモ"}));
    assert_eq!(
        a.run(json!({"op":"menu"}))["shortcuts"]["favorites"][0]["name"],
        "旅のメモ"
    );
    assert_eq!(
        a.send(3, "続き")["job"]["turns"],
        json!(["以前の会話", "保存した回答", "続き"])
    );
    let v = a.run(json!({"op":"favorite","id":id(1),"value":false}));
    assert_eq!(v["shortcuts"]["count"], 0);
    assert_eq!(a.finish(3, "続きの回答")["chat"]["favorite"], false);
    a.run(json!({"op":"favorite","id":id(1),"value":true}));
    let menu = a.run(json!({"op":"remove","id":id(1)}));
    assert_eq!(menu["shortcuts"]["count"], 0);
    assert_eq!(menu["shortcuts"]["last"]["id"], id(2));
}

#[test]
fn favorite_search_filters_before_paging_and_preserves_date_order() {
    let a = app();
    for i in 1..=46 {
        a.run(json!({"op":"new"}));
        a.send(i, &format!("京都 Kyoto 旅行 {i}"));
        a.finish(i, "回答");
    }
    for i in (1..=46).rev().filter(|i| i % 2 == 0) {
        a.run(json!({"op":"favorite","id":id(i),"value":true}));
    }
    let home = a.run(json!({"op":"menu"}));
    assert_eq!(home["shortcuts"]["count"], 23);
    assert_eq!(home["shortcuts"]["favorites"].as_array().unwrap().len(), 3);
    assert_eq!(home["shortcuts"]["favorites"][2]["id"], id(42));
    let page = a.run(json!({"op":"history","favoritesOnly":true,"query":"kYOto"}));
    assert_eq!(page["rows"].as_array().unwrap().len(), 20);
    assert_eq!(page, a.run(json!({"op":"history","favoritesOnly":true})));
    assert_eq!(page["rows"][0]["id"], id(46));
    assert_eq!(page["rows"][19]["id"], id(8));
    assert_eq!(page["more"], true);
    let last = a.run(json!({"op":"history","favoritesOnly":true,"query":"京都","start":20}));
    assert_eq!(last["rows"].as_array().unwrap().len(), 3);
    assert_eq!(last["rows"][2]["id"], id(2));
    assert_eq!(last["more"], false);
    let res = a.run(json!({"op":"history","favoritesOnly":true,"query":"旅行 31"}));
    assert_eq!(res["rows"], json!([]));
    let all = a.run(json!({"op":"history"}));
    assert_eq!(all["rows"][1]["id"], id(45));
    assert_eq!(all["rows"][1]["favorite"], false);
    let shortcuts = a.run(json!({"op":"favorite","id":id(44),"value":false}));
    assert_eq!(shortcuts["shortcuts"]["favorites"][2]["id"], id(40));
}

#[test]
fn lite_can_resume_a_saved_conversation_after_registration() {
    let a = app();
    assert_eq!(a.run(json!({"op":"menu","lite":true}))["models"], json!([]));
    a.run(json!({"op":"register","type":"chat","name":"小型モデル","id":id(101),"lite":true,"newChat":true}));
    a.send(1, "こんにちは");
    a.finish(1, "こんにちは。");
    a.run(json!({"op":"favorite","id":id(1),"value":true}));
    let v =
        a.run(json!({"op":"register","type":"image","name":"水彩画","id":id(102),"newChat":true}));
    assert!(v["chat"].is_null());
    assert_eq!(v["active"], id(102));
    a.send(2, "a crane");
    a.finish(2, "");
    a.run(json!({"op":"favorite","id":id(2),"value":true}));
    let saved = a.run(json!({"op":"menu","lite":true}));
    assert_eq!(saved["shortcuts"]["favorites"][0]["image"], true);
    assert_eq!(saved["shortcuts"]["favorites"][1]["image"], false);
    let v = a.run(json!({"op":"open","id":id(1)}));
    assert_eq!(v["active"], id(101));
    assert_eq!(v["chat"]["entries"][0]["reply"], "こんにちは。");
}

#[test]
fn legacy_picture_preferences_and_atomic_validation() {
    let a = app();
    let legacy =
        json!({"budget":256,"resolution":512,"active":"","current":"","models":[],"chats":[]});
    let file = a.0.join("nagi.json");
    fs::write(&file, legacy.to_string()).unwrap();
    let st = a.run(json!({"op":"menu","lite":true}));
    assert_eq!(st["imageSettings"]["height"], 512);
    assert_eq!(st["imageSettings"]["width"], 512);
    assert_eq!(st["imageSettings"]["steps"], 16);
    assert_eq!(st["imageSettings"]["prediction"], "auto");
    assert_eq!(st["imageSettings"]["cache"], "off");
    assert_eq!(st["imageSettings"]["weightType"], "auto");
    assert_eq!(st["imageSettings"]["flowShift"], 0.0);
    assert_eq!(st["loras"], json!([]));
    let mut v = st["imageSettings"].clone();
    v["width"] = json!(421);
    v["height"] = json!(1024);
    v["steps"] = json!(50);
    v["cfg"] = json!(5.5);
    v["sampler"] = json!("er_sde");
    v["schedule"] = json!("beta");
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    v["sampler"] = json!("res_multistep");
    v["schedule"] = json!("ays");
    for pred in ["auto", "eps", "v", "edm_v", "flow", "flux_flow"] {
        v["prediction"] = json!(pred);
        a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    }
    for cm in ["off", "fast", "spectrum"] {
        v["cache"] = json!(cm);
        a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    }
    for wt in ["auto", "none", "q8_0", "q4_0"] {
        v["weightType"] = json!(wt);
        a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    }
    for fs_val in [json!(0.0), json!(0.5), json!(3.0), json!(3.5), json!(20.0)] {
        v["flowShift"] = fs_val;
        a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    }
    // Omitted new fields default back cleanly for backwards compatibility.
    let mut legacy_req = v.clone();
    for k in [
        "prediction",
        "rngType",
        "samplerRngType",
        "flowShift",
        "eta",
        "distilledGuidance",
        "cfgRescale",
        "ztsnr",
        "cache",
        "weightType",
    ] {
        legacy_req.as_object_mut().unwrap().remove(k);
    }
    let after_legacy = a.run(json!({"op":"settings","imageSettings":legacy_req,"budget":1024}));
    assert_eq!(after_legacy["imageSettings"]["prediction"], "auto");
    assert_eq!(after_legacy["imageSettings"]["rngType"], "auto");
    assert_eq!(after_legacy["imageSettings"]["samplerRngType"], "auto");
    assert_eq!(after_legacy["imageSettings"]["flowShift"], 0.0);
    assert_eq!(after_legacy["imageSettings"]["eta"], 0.0);
    assert_eq!(after_legacy["imageSettings"]["distilledGuidance"], 0.0);
    assert_eq!(after_legacy["imageSettings"]["cfgRescale"], 0.0);
    assert_eq!(after_legacy["imageSettings"]["ztsnr"], "auto");
    assert_eq!(after_legacy["imageSettings"]["cache"], "off");
    assert_eq!(after_legacy["imageSettings"]["weightType"], "auto");
    v["cache"] = json!("fast");
    v["weightType"] = json!("q8_0");
    v["sampler"] = json!("dpm++2m");
    v["schedule"] = json!("karras");
    v["negative"] = json!("文字・ロゴ");
    v["clipSkip"] = json!(2);
    v["prediction"] = json!("v");
    v["rngType"] = json!("cuda");
    v["samplerRngType"] = json!("cpu");
    v["flowShift"] = json!(3.0);
    v["eta"] = json!(0.5);
    v["distilledGuidance"] = json!(3.5);
    v["cfgRescale"] = json!(0.7);
    v["ztsnr"] = json!("on");
    v["seed"] = json!(0);
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    v["steps"] = json!(1);
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    v["width"] = json!(832);
    v["height"] = json!(1216);
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    v["width"] = json!(1920);
    v["height"] = json!(1080);
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    v["width"] = json!(2048);
    v["height"] = json!(2048);
    v["weightType"] = json!("q5_K");
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024,"thinking":true}));
    assert_eq!(a.run(json!({"op":"load"}))["thinking"], true);
    assert!(execute(&a.0, json!({"op":"settings","imageSettings":v,"budget":1024,"thinking":"yes"})).is_err());
    v["weightType"] = json!("q4_K");
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024,"thinking":false}));
    assert_eq!(a.run(json!({"op":"load"}))["thinking"], false);
    v["width"] = json!(421);
    v["height"] = json!(1024);
    v["steps"] = json!(100);
    v["weightType"] = json!("q8_0");
    a.run(json!({"op":"settings","imageSettings":v,"budget":1024}));
    let before = fs::read(&file).unwrap();
    for (key, bad) in [
        ("width", json!(255)),
        ("height", json!(2049)),
        ("height", json!(320.5)),
        ("width", json!("450")),
        ("steps", json!(0)),
        ("steps", json!(101)),
        ("cfg", json!(15.5)),
        ("cfg", json!(2.3)),
        ("sampler", json!("unsupported")),
        ("schedule", json!("other")),
        ("cache", json!("unknown")),
        ("weightType", json!("f16")),
        ("seed", json!(-1)),
        ("seed", json!(2147483648u32)),
        ("clipSkip", json!(3)),
        ("prediction", json!("invalid")),
        ("rngType", json!("invalid")),
        ("flowShift", json!(-0.5)),
        ("flowShift", json!(20.5)),
        ("samplerRngType", json!("invalid")),
        ("eta", json!(-0.1)),
        ("eta", json!(2.5)),
        ("distilledGuidance", json!(-0.5)),
        ("distilledGuidance", json!(15.5)),
        ("cfgRescale", json!(-0.1)),
        ("cfgRescale", json!(1.1)),
        ("ztsnr", json!("maybe")),
        ("negative", json!("金".repeat(601))),
    ] {
        let mut invalid = v.clone();
        invalid[key] = bad;
        assert!(execute(
            &a.0,
            json!({"op":"settings","budget":256,"imageSettings":invalid})
        )
        .is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
    }
    a.run(json!({"op":"register","type":"image","name":"SD","id":id(7),"size":100}));
    let sent = a.send(1, "blue lake");
    assert_eq!(sent["job"]["imageSettings"], v);
    assert_eq!(sent["view"]["chat"]["entries"][0]["imageSettings"], v);
    a.finish(1, "");
    v["seed"] = Value::Null;
    v["width"] = json!(256);
    a.run(json!({"op":"settings","budget":512,"imageSettings":v}));
    let second = a.send(2, "blue lake");
    assert_eq!(second["job"]["imageSettings"]["seed"], 2);
    assert!(second["view"]["imageSettings"]["seed"].is_null());
    assert_eq!(
        second["view"]["chat"]["entries"][0]["imageSettings"]["seed"],
        0
    );
    assert_eq!(
        second["view"]["chat"]["entries"][0]["imageSettings"]["width"],
        421
    );
    // Optional per-model imageSettings: saved independently, falls back when absent, and can be cleared.
    a.run(json!({"op":"register","type":"image","name":"SD2","id":id(8),"size":100}));
    let global_before = a.run(json!({"op":"load"}))["imageSettings"].clone();
    let mut custom = global_before.clone();
    custom["steps"] = json!(4);
    custom["cfg"] = json!(1.0);
    a.run(json!({"op":"settings","budget":512,"imageSettings":custom,"modelId":id(7)}));
    let loaded = a.run(json!({"op":"load"}));
    assert_eq!(loaded["imageSettings"], global_before);
    assert!(execute(
        &a.0,
        json!({"op":"settings","budget":512,"clearModelSettings":true})
    )
    .is_err());
    assert!(execute(
        &a.0,
        json!({"op":"settings","budget":512,"imageSettings":custom,"modelId":"qwen"})
    )
    .is_err());
    let sd2_job = a.send(3, "hills");
    assert_eq!(sd2_job["job"]["imageSettings"]["steps"], global_before["steps"]);
    a.finish(3, "");
    a.run(json!({"op":"select","id":id(7)}));
    let sd1_job = a.send(4, "hills");
    assert_eq!(sd1_job["job"]["imageSettings"]["steps"], 4);
    assert_eq!(sd1_job["job"]["imageSettings"]["cfg"], 1.0);
    a.finish(4, "");
    a.run(json!({"op":"settings","budget":512,"modelId":id(7),"clearModelSettings":true}));
    let sd1_reset_job = a.send(5, "hills");
    assert_eq!(
        sd1_reset_job["job"]["imageSettings"]["steps"],
        global_before["steps"]
    );
    a.finish(5, "");
}

#[test]
fn builtin_storage_release_and_restore() {
    let a = app();
    a.send(3, "keep");
    a.finish(3, "answer");
    a.run(json!({"op":"favorite","id":id(3),"value":true}));
    fs::write(a.0.join("qwen.model"), b"12345").unwrap();
    fs::write(a.0.join("qwen.tmp"), b"buf").unwrap();
    let st = a.run(json!({"op":"storage","free":786}));
    assert_eq!(st["used"], 8);
    assert_eq!(st["free"], 786);
    assert_eq!(st["canRestore"], false);
    assert!(execute(&a.0, json!({"op":"disableBuiltin","id":"qwen","lite":true})).is_err());
    let st = a.run(json!({"op":"disableBuiltin","id":"qwen"}));
    assert!(st["models"].as_array().unwrap().is_empty());
    assert_eq!(st["chat"]["entries"][0]["reply"], "answer");
    assert_eq!(st["shortcuts"]["count"], 1);
    for f in ["qwen.model", "qwen.tmp"] {
        assert!(!a.0.join(f).exists());
    }
    let st = a.run(json!({"op":"storage"}));
    assert_eq!(st["used"], 0);
    assert_eq!(st["canRestore"], true);
    let st = a.run(json!({"op":"restoreBuiltin"}));
    assert_eq!(st["active"], "qwen");
    assert_eq!(st["models"].as_array().unwrap().len(), 1);
    assert!(execute(&a.0, json!({"op":"restoreBuiltin"})).is_err());
    let lite = app();
    assert!(!lite.run(json!({"op":"storage","lite":true}))["canRestore"]
        .as_bool()
        .unwrap());
    assert!(execute(&lite.0, json!({"op":"restoreBuiltin","lite":true})).is_err());
}

#[test]
fn adapter_isolation_limits_and_history_after_removal() {
    let a = app();
    for n in [3, 4] {
        a.run(json!({"op":"register","type":"image","name":format!("sd{n}"),"id":id(n),"size":30}));
    }
    for n in [5, 6, 7, 8] {
        a.run(json!({"op":"registerLora","type":"image","name":format!("LoRA{n}"),"id":id(n),"size":5}));
        fs::write(a.0.join(format!("{}.lora", id(n))), b"12345").unwrap();
    }
    a.run(json!({"op":"registerLora","type":"chat","name":"chat","id":id(9),"size":20,"target":"qwen","weight":0.55}));
    assert_eq!(a.run(json!({"op":"storage"}))["loraBytes"], 20);
    assert!(execute(
        &a.0,
        json!({"op":"registerLora","type":"chat","name":"chat","id":id(10),"size":1})
    )
    .is_err());
    for list in [
        json!([{"id":id(9),"weight":1.0}]),
        json!([{"id":id(5),"weight":0}]),
        json!([{"id":id(5),"weight":2.01}]),
        json!([{"id":id(5),"weight":0.072}]),
        json!([{"id":id(5),"weight":1.0},{"id":id(5),"weight":0.7}]),
        json!([{"id":"../qwen","weight":1.0}]),
        json!([{"id":id(5),"weight":1},{"id":id(6),"weight":0.7},{"id":id(7),"weight":1},{"id":id(8),"weight":0.7}]),
    ] {
        assert!(execute(&a.0, json!({"op":"setLoras","id":id(4),"loras":list})).is_err());
    }
    let refs =
        json!([{"id":id(5),"weight":0.05},{"id":id(6),"weight":1.45},{"id":id(7),"weight":2}]);
    a.run(json!({"op":"setLoras","id":id(4),"loras":refs}));
    a.run(json!({"op":"setLoras","id":id(3),"loras":[{"id":id(5),"weight":0.95}]}));
    let v = a.send(10, "sunset");
    assert_eq!(v["job"]["loras"][1]["weight"], 1.45);
    assert_eq!(v["job"]["loras"][2]["name"], "LoRA7");
    a.finish(10, "");
    a.run(json!({"op":"setLoras","id":id(4),"loras":[]}));
    assert_eq!(
        a.run(json!({"op":"load"}))["models"][2]["loraWeights"][id(6)],
        1.45
    );
    a.run(json!({"op":"setLoras","id":id(4),"loras":refs}));
    let v = a.run(json!({"op":"forgetLora","id":id(5)}));
    assert_eq!(v["chat"]["entries"][0]["loras"][0]["name"], "LoRA5");
    assert_eq!(v["models"][1]["loras"], json!([]));
    assert_eq!(v["models"][2]["loras"].as_array().unwrap().len(), 2);
    assert!(v["models"][2]["loraWeights"][id(5)].is_null());
    assert!(!a.0.join(format!("{}.lora", id(5))).exists());
    assert!(a.0.join(format!("{}.lora", id(6))).exists());
    assert_eq!(a.run(json!({"op":"forget","id":id(4)}))["active"], id(3));
    assert_eq!(a.send(11, "sky")["job"]["loras"], json!([]));
    a.finish(11, "");
    a.run(json!({"op":"select","id":"qwen"}));
    let job = a.send(12, "question")["job"].clone();
    assert_eq!(job["loras"][0]["id"], id(9));
    assert!(job["imageSettings"].is_null());
    assert!(execute(&a.0, json!({"op":"forgetLora","id":"../not-a-file"})).is_err());
}

#[test]
fn failed_file_delete_keeps_the_registration() {
    let a = app();
    a.run(json!({"op":"register","type":"chat","name":"two","id":id(31)}));
    fs::create_dir(a.0.join(format!("{}.model", id(31)))).unwrap();
    assert!(execute(&a.0, json!({"op":"forget","id":id(31)})).is_err());
    assert_eq!(a.run(json!({"op":"load"}))["active"], id(31));
}

#[test]
fn four_b_upgrade_and_selection() {
    let a = app();
    let fresh = a.run(json!({"op":"menu","fourB":true}));
    assert_eq!(fresh["models"], json!([]));
    a.send(1, "残す会話");
    a.finish(1, "返答");
    let upgraded = a.run(json!({"op":"menu","fourB":true}));
    assert_eq!(upgraded["models"], json!([]));
    assert_eq!(upgraded["shortcuts"]["last"]["id"], id(1));
    let v=a.run(json!({"op":"register","fourB":true,"preferred":true,"name":"Qwen3.5 4B","id":id(2),"type":"chat","size":2700000000u64,"newChat":true}));
    assert_eq!(v["active"], id(2));
    assert_eq!(v["models"][0]["preferred"], true);
    assert_eq!(
        a.run(json!({"op":"storage","fourB":true}))["canRestore"],
        false
    );
    a.run(json!({"op":"forget","id":id(2),"fourB":true}));
    assert_eq!(
        a.run(json!({"op":"menu","fourB":true}))["models"],
        json!([])
    );
}

#[test]
fn upgrade_keeps_expanded_model_and_avoids_auto_download_name_collision() {
    let a = app();
    a.send(1, "過去の会話");
    a.finish(1, "返答");
    fs::File::create(a.0.join("qwen.model"))
        .unwrap()
        .set_len(396705472)
        .unwrap();
    let meta = json!({"bytes":2300000000u64,"total":2740937888u64,"free":3910000000u64,"reserve":64000000});
    let home = a.run(json!({"op":"menu","fourB":true,"setup":meta}));
    assert_eq!(home["models"][0]["id"], "qwen");
    assert_eq!(home["setup"], meta);
    let storage = a.run(json!({"op":"storage","fourB":true,"setup":meta}));
    assert_eq!(storage["setup"], meta);
    assert_eq!(storage["used"], 396705472);
    a.run(json!({"op":"register","id":id(2),"fourB":true,"name":"Qwen3.5 4B","type":"chat"}));
    let v=a.run(json!({"op":"register","id":id(3),"fourB":true,"preferred":true,"downloaded":true,"name":"Qwen3.5 4B","type":"chat","size":2740937888u64}));
    assert_eq!(v["active"], id(3));
    assert_eq!(v["models"][0]["name"], "Qwen3.5 4B (2)");
    assert_eq!(v["models"][0]["downloaded"], true);
    assert_eq!(v["chat"]["entries"][0]["reply"], "返答");
    assert!(execute(&a.0,json!({"op":"register","id":id(4),"fourB":true,"downloaded":true,"preferred":true,"name":"Qwen3.5 4B","type":"chat"})).is_err());
    a.run(json!({"op":"disableBuiltin","id":"qwen","fourB":true}));
    assert!(execute(&a.0, json!({"op":"restoreBuiltin","fourB":true})).is_err());
    let v =
        a.run(json!({"op":"register","id":id(5),"fourB":true,"name":"Qwen3 0.6B","type":"chat"}));
    assert_eq!(v["active"], id(5));
}

#[test]
fn missing_chat_model_does_not_switch_to_drawing() {
    let a = app();
    a.send(1, "文章だけ");
    a.finish(1, "返答");
    a.run(json!({"op":"register","type":"image","name":"画像専用","id":id(2),"newChat":true}));
    a.run(json!({"op":"disableBuiltin","id":"qwen"}));
    let v = a.run(json!({"op":"open","id":id(1)}));
    assert_eq!(v["active"], "");
    assert_eq!(v["chat"]["entries"][0]["text"], "文章だけ");
    assert!(execute(&a.0, json!({"op":"send","id":id(3),"text":"テスト"})).is_err());
    a.run(json!({"op":"register","type":"chat","name":"代わりのモデル","id":id(4)}));
    let v = a.run(json!({"op":"open","id":id(1)}));
    assert_eq!(v["active"], id(4));
    assert_eq!(a.send(5, "開始")["job"]["turns"], json!(["開始"]));
}

#[test]
fn bound_job_size_keep_complete_pairs_and_retain_history() {
    let a = app();
    for i in 1..=16 {
        a.send(i, &format!("質問{i}{}", "猫".repeat(1650)));
        a.finish(i, &format!("応答{i}"));
    }
    let out = a.send(17, "今回");
    let turns = out["job"]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 7);
    assert!(turns[0].as_str().unwrap().starts_with("質問14"));
    assert_eq!(turns[5], "応答16");
    assert_eq!(turns[6], "今回");
    assert!(out["job"].to_string().len() < 17000);
    assert_eq!(out["view"]["chat"]["entries"].as_array().unwrap().len(), 17);
    a.finish(17, "はい");
    assert!(execute(&a.0, json!({"op":"send","id":id(18),"text":"a\u{0000}b"})).is_err());
}

#[test]
fn malformed_history_cannot_overwrite_index_or_other_chats() {
    let a = app();
    a.send(1, "最初");
    a.finish(1, "回答");
    a.run(json!({"op":"new"}));
    a.send(2, "別の会話");
    a.finish(2, "別の回答");
    let index = a.0.join("nagi.json");
    let before = fs::read(&index).unwrap();
    for bad in ["null", "[]", "{}", "[1]"] {
        fs::write(a.0.join(format!("{}-2.json", id(1))), bad).unwrap();
        assert!(execute(&a.0, json!({"op":"open","id":id(1)})).is_err());
        assert_eq!(fs::read(&index).unwrap(), before);
        assert_eq!(
            a.run(json!({"op":"load"}))["chat"]["entries"][0]["reply"],
            "別の回答"
        );
    }
    for bad in [
        "null",
        r#"{"models":[],"chats":[{}]}"#,
        r#"{"models":{},"chats":[]}"#,
    ] {
        fs::write(&index, bad).unwrap();
        assert!(execute(&a.0, json!({"op":"menu"})).is_err());
        assert_eq!(fs::read_to_string(&index).unwrap(), bad);
    }
}

#[test]
fn appearance_is_checked_and_does_not_touch_conversation_payloads() {
    let a = app();
    assert!(a.run(json!({"op":"menu"}))["appearance"].is_null());
    a.send(1, "質問");
    a.finish(1, "回答");
    let initial = a.run(json!({"op":"load"}));
    let cmd = json!({"op":"appearance","theme":"dark","font":18,"enterSends":true});
    let saved = a.run(cmd.clone());
    assert_eq!(saved, json!({"theme":"dark","font":18,"enterSends":true}));
    for (key, value) in [
        ("font", json!(44)),
        ("theme", json!("red")),
        ("enterSends", json!("true")),
    ] {
        let mut invalid = cmd.clone();
        invalid[key] = value;
        assert!(execute(&a.0, invalid).is_err());
    }
    assert_eq!(a.run(json!({"op":"menu"}))["appearance"], saved);
    assert_eq!(a.run(json!({"op":"load"}))["chat"], initial["chat"]);
}

#[test]
fn saved_prompts_are_private_to_the_library_and_revision_checked() {
    let a = app();
    let read = || a.run(json!({"op":"prompts"}));
    assert_eq!(read(), json!({"revision":0,"items":[]}));
    let new_prompt =
        json!({"op":"savePrompt","revision":0,"type":"chat","title":" 例文 ","text":"Hello\n世界"});
    let first = a.run(new_prompt.clone());
    assert_eq!(first["items"][0]["title"], "例文");
    assert_eq!(first["items"][0]["text"], "Hello\n世界");
    assert_eq!(first, read());
    assert!(execute(&a.0, new_prompt).is_err());
    assert!(execute(&a.0, json!({"op":"deletePrompt","revision":1,"index":1})).is_err());
    assert!(execute(&a.0, json!({"op":"savePrompt","revision":1,"index":0,"type":"chat","title":"長文","text":"字".repeat(5334)})).is_err());
    assert_eq!(first, read());
    let updated = a.run(json!({"op":"savePrompt","revision":1,"index":0,"type":"image","title":"夜空","text":"starry sky"}));
    assert_eq!(updated["items"].as_array().unwrap().len(), 1);
    assert_eq!(updated["items"][0]["type"], "image");
    assert!(!a
        .run(json!({"op":"menu"}))
        .to_string()
        .contains("starry sky"));
    assert!(execute(&a.0, json!({"op":"deletePrompt","revision":1,"index":0})).is_err());
    assert_eq!(read(), updated);
    a.run(json!({"op":"deletePrompt","revision":2,"index":0}));
    assert_eq!(read(), json!({"revision":3,"items":[]}));
    fs::write(a.0.join("prompts.json"), "invalid").unwrap();
    assert!(execute(&a.0, json!({"op":"prompts"})).is_err());
    assert!(a.run(json!({"op":"menu"}))["models"].is_array());
}

#[test]
fn clear_model_settings_does_not_overwrite_budget_or_compute() {
    let a = app();
    a.run(json!({"op":"register","type":"image","name":"Img","id":id(70),"size":1024}));
    a.run(json!({
        "op": "settings",
        "budget": 1024,
        "compute": "cpu",
        "highPerformance": true,
        "resolution": 512,
        "modelId": id(70)
    }));
    // Clearing per-model settings without sending budget must keep budget=1024 and compute="cpu".
    let cleared = a.run(json!({
        "op": "settings",
        "modelId": id(70),
        "clearModelSettings": true
    }));
    assert_eq!(cleared["budget"], 1024);
    assert_eq!(cleared["compute"], "cpu");
    assert_eq!(cleared["highPerformance"], true);
    let m = cleared["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id(70))
        .unwrap();
    assert!(m.get("imageSettings").is_none());
}

#[test]
fn lora_duplicate_name_check_is_unicode_case_insensitive() {
    let a = app();
    a.run(json!({"op":"registerLora","id":id(71),"type":"chat","name":"Éclair","size":1024}));
    assert!(execute(
        &a.0,
        json!({"op":"registerLora","id":id(72),"type":"chat","name":"éclair","size":1024})
    )
    .is_err());
}
