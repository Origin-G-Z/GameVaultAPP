use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, Window, WindowBuilder},
};
use windows_sys::Win32::{Foundation::*, System::Threading::*};
use wry::{WebContext, WebView, WebViewBuilder, http::Response};

fn asset(url: &str, shared: &Shared) -> Response<Vec<u8>> {
    let mut resp = Response::builder()
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff");
    let result = match url {
        "/" | "/mini" => Some((
            "text/html; charset=utf-8",
            include_bytes!("../ui/index.html").to_vec(),
        )),
        "/field.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/field.js").to_vec(),
        )),
        "/annual.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/annual.js").to_vec(),
        )),
        "/release.css" => Some(("text/css", include_bytes!("../ui/release.css").to_vec())),
        "/drive.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/drive.js").to_vec(),
        )),
        "/drive.css" => Some(("text/css", include_bytes!("../ui/drive.css").to_vec())),
        "/journal.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/journal.js").to_vec(),
        )),
        "/journal.css" => Some(("text/css", include_bytes!("../ui/journal.css").to_vec())),
        "/app.css" => Some(("text/css", include_bytes!("../ui/app.css").to_vec())),
        "/panels.css" => Some(("text/css", include_bytes!("../ui/panels.css").to_vec())),
        "/assistant.css" => Some(("text/css", include_bytes!("../ui/assistant.css").to_vec())),
        "/assistant.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/assistant.js").to_vec(),
        )),
        "/panels.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/panels.js").to_vec(),
        )),
        "/app.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/app.js").to_vec(),
        )),
        "/space.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/space.js").to_vec(),
        )),
        "/space.css" => Some(("text/css", include_bytes!("../ui/space.css").to_vec())),
        "/experience.js" => Some((
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/experience.js").to_vec(),
        )),
        "/experience.css" => Some(("text/css", include_bytes!("../ui/experience.css").to_vec())),
        "/ridge" => Some(("image/png", include_bytes!("../assets/ridge.png").to_vec())),
        "/aurora" => Some(("image/png", include_bytes!("../assets/aurora.png").to_vec())),
        "/harbor" => Some(("image/png", include_bytes!("../assets/harbor.png").to_vec())),
        _ => {
            let mut parts = url.trim_start_matches('/').split('/');
            let category = parts.next().unwrap_or("");
            let id = parts.next().unwrap_or("");
            let path = {
                let db = shared.lock().unwrap();
                let game = db.games.iter().find(|g| g.id == id);
                match category {
                    "gallery" => db.gallery.get(id).cloned(),
                    "cover" => game.map(|g| g.art().to_owned()),
                    "banner" => game.map(|g| g.banner.clone()),
                    "shot" => game
                        .and_then(|g| g.shots.get(parts.next()?.parse::<usize>().ok()?).cloned()),
                    _ => None,
                }
            };
            path.filter(|p| {
                picture(p) && fs::metadata(p).is_ok_and(|m| m.len() <= 64 * 1024 * 1024)
            })
            .and_then(|p| {
                let mime = match p.extension()?.to_str()?.to_lowercase().as_str() {
                    "jpg" | "jpeg" => "image/jpeg",
                    "webp" => "image/webp",
                    "avif" => "image/avif",
                    "gif" => "image/gif",
                    "bmp" => "image/bmp",
                    _ => "image/png",
                };
                Some((mime, fs::read(p).ok()?))
            })
        }
    };
    let (mime, data) = result.unwrap_or_else(|| {
        resp = Response::builder().status(404);
        ("text/plain", vec![])
    });
    resp.header("Content-Type", mime).body(data).unwrap()
}
fn view(
    w: &Window,
    ctx: &mut WebContext,
    mini: bool,
    shared: Shared,
    proxy: Proxy,
) -> Result<WebView> {
    let url = if mini {
        "http://vault.localhost/mini"
    } else {
        "http://vault.localhost/"
    };
    // Large libraries can request hundreds of thumbnails in a single frame.
    // Keep the outstanding file reads bounded and off the event loop.
    let (assets, requests) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
    let queue = Arc::new(Mutex::new(requests));
    for _ in 0..if mini { 1 } else { 3 } {
        let queue = queue.clone();
        thread::spawn(move || {
            loop {
                let task = queue.lock().unwrap().recv();
                match task {
                    Ok(load) => load(),
                    Err(_) => break,
                }
            }
        });
    }
    Ok(WebViewBuilder::new_with_web_context(ctx)
        .with_background_color((23, 24, 26, 255))
        .with_devtools(false)
        .with_asynchronous_custom_protocol("vault".into(), move |_, req, res| {
            let db = shared.clone();
            let _ = assets.send(Box::new(move || res.respond(asset(req.uri().path(), &db))));
        })
        .with_navigation_handler(move |target| target == url || target == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Ok(msg) = serde_json::from_str::<Value>(req.body()) {
                let _ = proxy.send_event(EventMsg::Command(mini, msg));
            }
        })
        .with_url(url)
        .build(w)?)
}
fn show(win: &Window, view: &WebView, visible: bool) {
    win.set_visible(visible);
    if visible {
        win.set_focus();
        let _ = view.focus();
        let _ = view.evaluate_script("window.wake?.()");
    }
}
pub fn run() -> Result<()> {
    let restarting = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--after-update");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        unsafe {
            let h = CreateMutexW(
                std::ptr::null(),
                0,
                wide(r"Local\GameVault.Desktop.v1").as_ptr(),
            );
            ensure!(!h.is_null(), "无法锁定游戏库");
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                if restarting && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(150));
                    continue;
                }
                ensure!(
                    tray::activate_existing(),
                    "已有旧版 GameVault 在运行，请先从任务栏退出旧版再打开新版。"
                );
                return Ok(());
            }
            break;
        }
    }
    let root = data_dir()?;
    let shared = Arc::new(Mutex::new(Library::load(&root)?));
    let event_loop = EventLoopBuilder::<EventMsg>::with_user_event().build();
    let monitor = event_loop.primary_monitor().context("未找到显示器")?;
    let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
    let width = (size.width * 0.91).clamp(880., 1440.);
    let height = (size.height * 0.88).clamp(580., 920.);
    let icon = Icon::from_rgba(
        include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba")).to_vec(),
        64,
        64,
    )
    .ok();
    let main = WindowBuilder::new()
        .with_window_classname(tray::CLASS)
        .with_title("GameVault  ·  游戏库")
        .with_window_icon(icon.clone())
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(840., 560.))
        .with_position(LogicalPosition::new(
            (size.width - width) / 2.,
            (size.height - height) / 2. - 12.,
        ))
        .with_decorations(false)
        .with_visible(false)
        .build(&event_loop)?;
    let mini = WindowBuilder::new()
        .with_title("GameVault  ·  随行助手")
        .with_window_icon(icon)
        .with_position(LogicalPosition::new(size.width - 456., 32.))
        .with_focused(false)
        .with_inner_size(LogicalSize::new(
            424.,
            (size.height - 90.).clamp(430., 628.),
        ))
        .with_resizable(false)
        .with_visible(false)
        .with_decorations(false)
        .with_always_on_top(true)
        .build(&event_loop)?;
    let mut ctx = WebContext::new(Some(root.join("WebView")));
    let main_view = view(
        &main,
        &mut ctx,
        false,
        shared.clone(),
        event_loop.create_proxy(),
    )?;
    let mini_view = view(
        &mini,
        &mut ctx,
        true,
        shared.clone(),
        event_loop.create_proxy(),
    )?;
    main.set_visible(true);
    main.set_focus();
    let _ = main_view.focus();
    let (tx, rx) = mpsc::channel::<Job>();
    let p = event_loop.create_proxy();
    let db = shared.clone();
    let mut work = Some(thread::spawn(move || worker(root, db, rx, p)));
    let mut sender = Some(tx);
    let p = event_loop.create_proxy();
    thread::spawn(move || system::hotkey(p));
    let pad_on = Arc::new(AtomicBool::new(false));
    let flag = pad_on.clone();
    let p = event_loop.create_proxy();
    thread::spawn(move || {
        let mut previous = 0;
        let mut held = Instant::now();
        loop {
            if !flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(160));
                previous = 0;
                continue;
            }
            let b = system::pad();
            if b != 0 && (previous != b || (b & 15 != 0 && held.elapsed().as_millis() > 240)) {
                if p.send_event(EventMsg::Pad(b)).is_err() {
                    break;
                }
                held = Instant::now();
            }
            previous = b;
            thread::sleep(Duration::from_millis(28));
        }
    });
    let mut hotkey_failed = false;
    let mut pad = false;
    let mut started = false;
    let mut busy = 0usize;
    let mut quitting = false;
    let mut flushing = false;
    let mut restart_update = false;
    let mut steam_serial = 0u64;
    let mut steam_cancel: Option<Arc<AtomicBool>> = None;
    let proxy = event_loop.create_proxy();
    let mut main_ready = false;
    let mut mini_ready = false;
    let mut guide_cache = guides::Cache::default();
    let mut guide_game = String::new();
    let mut silent_sync = false;
    let mut updater = updates::Updater::default();
    let mut catalog_busy = false;
    let hardware = hardware::sampler(proxy.clone());
    let mut translation_busy = [false; 2];
    let mut note_dirty = false;
    let mut status_icon = tray::Tray::new(main.hwnd() as HWND, event_loop.create_proxy());
    status_icon.refresh(&shared.lock().unwrap(), false);
    event_loop.run(move |event, _, control| {
        *control = updater.wake_at().map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        let _keep = &ctx;
        let fire = |small: bool, script: &str| {
            let _ = if small { &mini_view } else { &main_view }.evaluate_script(script);
        };
        let report=|up:&updates::Updater|{
            fire(false,&format!("window.updateReport?.({})",up.status()));
        };
        let broadcast = |data: &str| {
            let js = format!("window.update?.({data},{hotkey_failed})");
            if main_ready {
                fire(false, &js)
            }
            if mini_ready {
                fire(true, &js)
            }
        };
        let toggle = || show(&mini, &mini_view, !mini.is_visible());
        let restore=||{
            main.set_visible(true);
            main.set_minimized(false);
            main.set_focus();
            let _=main_view.focus();
        };
        let mut closing_window=false;
        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if window_id == mini.id() {
                    mini.set_visible(false)
                } else {
                    closing_window = true
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(f),
                ..
            } if window_id == main.id() => pad_on.store(f && pad, Ordering::Relaxed),
            Event::UserEvent(m) => match m {
                EventMsg::Command(small, v) => {
                    if flushing{return}
                    let w = if small { &mini } else { &main };
                    let action = v["action"].as_str().unwrap_or_default();
                    match action {
                        "drive" if !small=>{let _=sender.as_ref().unwrap().send((false,v,None));}
                        "exportLibrary"|"importLibrary" if !small=>{
                            let dialog=FileDialog::new().add_filter("GameVault 迁移文件",&["gvpack"]);
                            let path=if action=="exportLibrary"{
                                dialog.set_file_name(format!("GameVault-{}.gvpack",now())).save_file()
                            }else{dialog.pick_file()};
                            if path.is_some(){
                                busy+=1;
                                let _=sender.as_ref().unwrap().send((false,v,path));
                            }else{fire(false,"window.done('')")}
                        }
                        "sample" if small=>{
                            if mini.is_visible(){let _=hardware.try_send(());}
                        }
                        "snip"=>{
                            if steam_net::open("ms-screenclip:").is_err(){fire(small,"window.toast('请按 Win + Shift + S 框选截图')")}
                        }
                        "saveReport" if !small=>{
                            use base64::{Engine,engine::general_purpose::STANDARD};
                            let Some(raw)=v["png"].as_str().filter(|s|s.len()<=12_000_000) else{return};
                            let Ok(bytes)=STANDARD.decode(raw) else{return};
                            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n"){return}
                            let year=v["year"].as_u64().unwrap_or_default();
                            if let Some(file)=FileDialog::new().add_filter("PNG 图片",&["png"]).set_file_name(format!("GameVault-{year}.png")).save_file(){
                                if !file.extension().is_some_and(|e|e.eq_ignore_ascii_case("png")){
                                    fire(false,"window.toast('请选择 PNG 文件')");return
                                }
                                if fs::write(file,bytes).is_ok(){fire(false,"window.toast('已保存年度报告图片')")}
                                else{fire(false,"window.toast('图片写入失败，请检查文件权限')")}
                            }
                        }
                        "ocr"|"translate"=>{
                            let serial=v["serial"].as_u64().unwrap_or_default();
                            if translation_busy[small as usize]{
                                fire(small,&format!("window.translationResult?.({serial},'busy','','上一项任务正在进行，请稍候再试')"));
                            } else{
                                translation_busy[small as usize]=true;
                                let kind=action.to_owned();
                                let p=proxy.clone();
                                thread::spawn(move||{
                                    let result=translate::run(&v).map_err(|e|e.to_string());
                                    let _=p.send_event(EventMsg::Translation(small,serial,kind,result));
                                });
                            }
                        }
                        "lookupMetadata" if !small=>{
                            let serial=v["serial"].as_u64().unwrap_or_default();
                            let id=v["id"].as_str().unwrap_or_default();
                            let app=catalog::steam_app(id,v["app"].as_str().unwrap_or_default());
                            let valid=shared.lock().unwrap().games.iter().any(|g|g.id==id&&!g.hidden);
                            if catalog_busy||!valid {
                                fire(false,&format!("window.catalogResult({serial},null,'请稍候再试')"));
                            }else{
                                catalog_busy=true;
                                let p=proxy.clone();
                                thread::spawn(move||{
                                    let result=app.and_then(catalog::fetch).map_err(|e|e.to_string());
                                    let _=p.send_event(EventMsg::Catalog(serial,result));
                                });
                            }
                        }
                        "noteDirty" if small=>note_dirty=v["dirty"]==true,
                        "checkUpdate" if !small=>{updater.check(false,&proxy);report(&updater)}
                        "downloadUpdate" if !small=>{updater.download(&proxy);report(&updater)}
                        "cancelUpdate" if !small=>{updater.cancel();report(&updater)}
                        "releasePage" if !small=>{
                            if steam_net::open(updates::RELEASES).is_err(){fire(false,"window.toast('无法打开发布页')")}
                        }
                        "restartUpdate" if !small=>{
                            let idle=busy==0&&!note_dirty&&steam_cancel.is_none()&&!quitting&&
                                !shared.lock().unwrap().games.iter().any(|g|!g.running.is_empty());
                            if updater.can_install(idle){restart_update=true;quitting=true}
                            else{report(&updater)}
                        }
                        "guideSearch"=>{
                            let id=v["id"].as_str().unwrap_or_default();
                            if let Some(g)=shared.lock().unwrap().games.iter().find(|g|g.id==id&&!g.hidden){
                                guide_cache.request(g.id.clone(),g.name.clone(),true,&proxy);
                            }
                        }
                        "openGuide"=>{
                            let id=v["id"].as_str().unwrap_or_default();
                            if let Some(n)=v["index"].as_u64()&&guide_cache.open(id,n as usize).is_err(){
                                fire(small,"window.toast('无法打开攻略，请重新搜索')")
                            }
                        }
                        "guideAssistant" if !small=>{
                            let id=v["id"].as_str().unwrap_or_default();
                            show(&mini,&mini_view,true);
                            fire(true,&format!("window.lookupGame?.({})",json!(id)));
                        }
                        "autoGuides"=>{
                            if v["on"]!=true{
                                guide_cache.clear();
                                fire(true,"window.clearGuides?.()");fire(false,"window.clearGuides?.()");
                            }
                            busy+=1;
                            let _=sender.as_ref().unwrap().send((small,v,None));
                        }
                        "importPictures" if !small => {
                            let Some(paths) = FileDialog::new()
                                .set_title("导入首页大图或游戏库壁纸")
                                .add_filter(
                                    "图片",
                                    &["png", "jpg", "jpeg", "webp", "bmp", "gif", "avif"],
                                )
                                .pick_files()
                            else {
                                fire(false, "window.done('')");
                                return;
                            };
                            busy += 1;
                            let _ = sender.as_ref().unwrap().send((
                                false,
                                json!({"action":"#gallery","paths":paths}),
                                None,
                            ));
                        }
                        "findSaves" if !small => {
                            busy += 1;
                            let _ = sender.as_ref().unwrap().send((false, v, None));
                        }
                        "openSteam" => {
                            if steam_net::open("steam://open/main").is_err() {
                                fire(false, "window.toast('未能打开 Steam 客户端')")
                            }
                        }
                        "steamKeyPage" => {
                            let _ = steam_net::open("https://steamcommunity.com/dev/apikey");
                        }
                        "cancelSteam" => {
                            if let Some(flag) = steam_cancel.take() {
                                flag.store(true, Ordering::Relaxed)
                            }
                            steam_serial += 1;
                            fire(false, "window.steamDone('已取消同步')")
                        }
                        "bindSteam" if !small => {
                            if steam_cancel.is_some() {
                                return;
                            }
                            let old = shared.lock().unwrap().steam.clone();
                            silent_sync=v["silent"]==true;
                            let flag = Arc::new(AtomicBool::new(false));
                            steam_cancel = Some(flag.clone());
                            steam_serial += 1;
                            let serial = steam_serial;
                            let p = proxy.clone();
                            thread::spawn(move || {
                                let result = data_dir().and_then(|root| {
                                    steam::fetch(
                                        &root,
                                        old,
                                        v["method"].as_str().unwrap_or(""),
                                        v["token"].as_str().unwrap_or(""),
                                        &flag,
                                    )
                                });
                                let _ = p.send_event(EventMsg::Steam(
                                    serial,
                                    result.map_err(|e| e.to_string()),
                                ));
                            });
                        }
                        s if s.starts_with('#') => {}
                        "ready" => {
                            if small {
                                mini_ready = true
                            } else {
                                main_ready = true
                            }
                            fire(
                                small,
                                &format!(
                                    "window.update({},{});",
                                    serde_json::to_string(&*shared.lock().unwrap()).unwrap(),
                                    hotkey_failed
                                ),
                            );
                            if !guide_game.is_empty(){
                                fire(small,&format!("window.guideUpdate({},{},true)",json!(guide_game),json!(guide_cache.get(&guide_game))));
                            }
                            if !started && !small {
                                started = true;
                                let db=shared.lock().unwrap();
                                updater.configure(db.auto_update,db.auto_install,&proxy);
                                drop(db);
                                busy += 1;
                                let _ = sender.as_ref().unwrap().send((
                                    false,
                                    json!({"action":"init"}),
                                    None,
                                ));
                            }
                            if !small{report(&updater)}
                        }
                        "drag" => {
                            let _ = w.drag_window();
                        }
                        "max" => {
                            if !pad && !small {
                                w.set_maximized(!w.is_maximized())
                            }
                        }
                        "min" => w.set_minimized(true),
                        "close" => {
                            if small {
                                w.set_visible(false)
                            } else {
                                closing_window = true
                            }
                        }
                        "quit" if !small=>quitting=true,
                        "assistant" => toggle(),
                        "pad" => {
                            pad = !pad;
                            main.set_fullscreen(if pad {
                                Some(Fullscreen::Borderless(main.current_monitor()))
                            } else {
                                None
                            });
                            pad_on.store(pad, Ordering::Relaxed);
                            fire(false, &format!("window.controller({pad})"));
                        }
                        _ => {
                            let chosen = if matches!(
                                action,
                                "cover" | "album" | "saveDir" | "add" | "watch"
                            ) {
                                let Some(path) = pick(action) else {
                                    fire(small, "window.done('')");
                                    return;
                                };
                                Some(path)
                            } else {
                                None
                            };
                            busy += 1;
                            let _ = sender.as_ref().unwrap().send((small, v, chosen));
                        }
                    }
                }
                EventMsg::GameStarted(id,name,automatic)=>{
                    guide_game=id.clone();
                    if automatic {guide_cache.request(id.clone(),name,false,&proxy);}
                    let js=format!("window.guideUpdate?.({},{},true)",json!(id),json!(guide_cache.get(&id)));
                    fire(true,&js);fire(false,&js);
                }
                EventMsg::GuideResults(serial,id,hits)=>{
                    if guide_cache.finish(serial,id.clone(),hits){
                        let js=format!("window.guideUpdate?.({},{},false)",json!(id),json!(guide_cache.get(&id)));
                        fire(true,&js);fire(false,&js);
                    }
                }
                EventMsg::Candidates(id, request, list, error) => {
                    busy = busy.saturating_sub(1);
                    fire(
                        false,
                        &format!(
                            "window.candidates({},{request},{list},{});",
                            json!(id),
                            json!(error)
                        ),
                    )
                }
                EventMsg::Steam(serial, result) => {
                    if flushing{steam_cancel=None;return}
                    if serial != steam_serial {
                        return;
                    }
                    steam_cancel = None;
                    match result {
                        Ok(snapshot) => {
                            busy += 1;
                            let _ = sender.as_ref().unwrap().send((
                                false,
                                json!({"action":"#snapshot","snapshot":snapshot,"silent":silent_sync}),
                                None,
                            ));
                            fire(false, "window.steamDone('')")
                        }
                        Err(msg) => fire(false, &format!("window.steamDone({})", json!(msg))),
                    }
                }
                EventMsg::Tray(action)=>{
                    let picked=if matches!(action,tray::Action::Menu){status_icon.menu()}else{Some(action)};
                    match picked{
                        Some(tray::Action::Restore)=>restore(),
                        Some(tray::Action::Assistant)=>toggle(),
                        Some(tray::Action::Quit)=>quitting=true,
                        Some(tray::Action::ExplorerRestart)=>{
                            let visible=status_icon.refresh(&shared.lock().unwrap(),true);
                            if !visible&&!main.is_visible(){restore()}
                        }
                        _=>{}
                    }
                }
                EventMsg::Update(event)=>{
                    if updater.receive(event){
                        updater.after_check(&proxy);
                        report(&updater)
                    }
                }
                EventMsg::Tick(data)=>{
                    let js=format!("window.timeDelta?.({data})");
                    if main_ready {fire(false,&js)}
                    if mini_ready {fire(true,&js)}
                }
                EventMsg::Hardware(data)=>if mini_ready&&mini.is_visible(){fire(true,&format!("window.hardwareSample?.({data})"))},
                EventMsg::Translation(small,serial,kind,result)=>{
                    translation_busy[small as usize]=false;
                    let (text,error)=match result{Ok(t)=>(t,String::new()),Err(e)=>(String::new(),e)};
                    fire(small,&format!("window.translationResult?.({serial},{},{},{})",json!(kind),json!(text),json!(error)));
                }
                EventMsg::Warning(message)=>fire(false,&format!("window.toast?.({})",json!(message))),
                EventMsg::Flushed(result,reply)=>{
                    let mut exit=true;
                    let manual=restart_update;
                    match result{
                        Err(message)=>{
                            let choice=rfd::MessageDialog::new().set_title("未能保存游戏库")
                                .set_level(rfd::MessageLevel::Error)
                                .set_description(format!("{message}\n请检查磁盘空间和文件占用。继续退出可能丢失最近的计时，本次不会安装更新。"))
                                .set_buttons(rfd::MessageButtons::OkCancelCustom("返回 GameVault".into(),"仍然退出".into())).show();
                            exit=choice==rfd::MessageDialogResult::Custom("仍然退出".into());
                        }
                        Ok(idle)=>{
                            let safe=idle&&!note_dirty&&steam_cancel.is_none()&&busy==0;
                            let auto=updater.should_install()&&shared.lock().unwrap().auto_install;
                            if manual || (auto&&safe){
                                if !updater.can_install(safe)||!updater.install(manual){
                                    exit=false;
                                    report(&updater);
                                    fire(false,"window.settings?.('updates')");
                                }
                            }
                        }
                    }
                    let _=reply.send(exit);
                    if exit{
                        status_icon.remove();
                        sender.take();
                        if let Some(h)=work.take(){let _=h.join();}
                        *control=ControlFlow::Exit;
                        return;
                    }
                    flushing=false;
                    quitting=false;
                    restart_update=false;
                    restore();
                }
                EventMsg::Catalog(serial,result)=>{
                    catalog_busy=false;
                    let (data,error)=match result{Ok(data)=>(json!(data),String::new()),Err(error)=>(Value::Null,error)};
                    fire(false,&format!("window.catalogResult({serial},{data},{})",json!(error)))
                }
                EventMsg::Drive(status)=>fire(false,&format!("window.driveReport?.({status})")),
                EventMsg::State(data) => {
                    let available=status_icon.refresh(&shared.lock().unwrap(),false);
                    if !available&&!main.is_visible()&&!quitting {restore()}
                    broadcast(&data);
                    let (enabled,install)={let db=shared.lock().unwrap();(db.auto_update,db.auto_install)};
                    if started&&(enabled!=updater.enabled||install!=updater.on_exit){
                        updater.configure(enabled,install,&proxy);
                        report(&updater)
                    }
                }
                EventMsg::Toast(small, msg) => {
                    busy = busy.saturating_sub(1);
                    fire(small, &format!("window.done({})", json!(msg)))
                }
                EventMsg::Toggle => toggle(),
                EventMsg::HotkeyFailed => {
                    hotkey_failed = true;
                    fire(false, "window.hotkeyFailed=true")
                }
                EventMsg::Alarm => {
                    show(&mini, &mini_view, true);
                    fire(true, "window.ring()")
                }
                EventMsg::Pad(b) => {
                    if pad && pad_on.load(Ordering::Relaxed) {
                        fire(false, &format!("window.pad({b})"))
                    }
                }
            },
            _ => {}
        }
        if closing_window&&!quitting{
            let db=shared.lock().unwrap();
            let background=db.background_enabled();
            let tray_ready=background&&status_icon.refresh(&db,true);
            drop(db);
            if !background{quitting=true}
            else{
                if pad{
                    pad=false;
                    pad_on.store(false,Ordering::Relaxed);
                    main.set_fullscreen(None);
                    fire(false,"window.controller(false)");
                }
                if tray_ready{main.set_visible(false)}
                else{main.set_minimized(true)}
            }
        }
        if quitting && !flushing {
            if busy == 0 {
                flushing=true;
                if sender.as_ref().unwrap().send((false,json!({"action":"#flushExit"}),None)).is_err(){
                    rfd::MessageDialog::new().set_title("游戏库后台线程已停止").set_description("无法确认最后一次保存。本次不会安装更新，请重新启动程序检查游戏库。").show();
                    status_icon.remove();
                    *control=ControlFlow::Exit;
                }
            } else {
                fire(false, "window.toast('正在完成文件操作，完成后将自动退出')")
            }
        }
        if started&&!quitting{
            if updater.tick(Instant::now()){report(&updater);}
            if updater.due_now(){updater.check(true,&proxy);report(&updater);}
            if let Some(deadline)=updater.wake_at(){*control=ControlFlow::WaitUntil(deadline)}
        }
    })
}
