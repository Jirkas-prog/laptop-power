//! Uses an invisible private host, synthetic readings and a separate user data folder.
use super::*;
use crate::{dashboard, data::*, view::*, App};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::HGLOBAL;

thread_local! {
    static REPLIES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}
fn receive(s: &str) -> Option<u32> {
    REPLIES.with_borrow_mut(|v| v.push(s.to_string()));
    None
}

unsafe fn pump(done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(16);
    while !done() {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
            assert_ne!(msg.wParam.0, FAILED as usize, "renderer failure");
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        assert!(!fallback_active(), "WebView2 unavailable");
        assert!(Instant::now() < until, "timed out waiting for WebView2");
        std::thread::sleep(Duration::from_millis(5));
    }
}

unsafe fn capture(name: &str) {
    let Some(dir) = std::env::var_os("LP_CAPTURE") else {
        return;
    };
    let stream = StructuredStorage::CreateStreamOnHGlobal(HGLOBAL::default(), true).unwrap();
    let done = Rc::new(Cell::new(None));
    let finished = done.clone();
    controller()
        .unwrap()
        .CoreWebView2()
        .unwrap()
        .CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                finished.set(Some(result.is_ok()));
                Ok(())
            })),
        )
        .unwrap();
    pump(|| done.get().is_some());
    assert_eq!(done.get(), Some(true));
    let mut len = 0;
    stream.Seek(0, STREAM_SEEK_END, Some(&mut len)).unwrap();
    stream.Seek(0, STREAM_SEEK_SET, None).unwrap();
    let mut png = vec![0; len as usize];
    stream
        .Read(png.as_mut_ptr().cast(), len as u32, None)
        .ok()
        .unwrap();
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
}

#[test]
#[ignore = "Windows integration test with the WebView2 Runtime"]
fn hidden_dashboard() {
    let _sta = Apartment::enter();
    let mut app = App::new(true);
    // Drop six minutes of synthetic data between battery readings.
    // Saved test curves above must remain independent of sleep estimates.
    app.prefs.range = 1;
    app.history.drain(46..117);
    for sample in app.history.iter_mut().take(46) {
        sample.remaining = Some(45.672);
    }
    app.history[46].sleep = crate::sleep::Estimate::checked(&app.history[46], 360., 0.072);
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tmp")
        .join(format!("lp-web-test-{}", std::process::id()));
    let doc=dashboard::html().replace("</script>",r#"
    bridge.addEventListener('message',e=>{
      const check=(ok,name)=>{if(!ok) throw Error(name)};
      try{
        const page=e.data.page;
        check($('h1') && $('.navitem.on')?.dataset.a==page,'page');
        for(const x of $$('main,.card,.headline,.bar,.stat,.trackhead,.spec,.app,.appmeter')){
          if(x.scrollWidth>x.clientWidth+2)throw Error(x.className+' '+x.textContent.slice(0,12)+' '+x.scrollWidth+'/'+x.clientWidth);
        }
        check(document.documentElement.classList.contains('light')!==state.dark,'theme');
        if(page===10){
          check($$('.stat').length===4 && $('.chart path'),'cards');
          if(state.data.points.some(p=>p[8])){
            $('[data-a="stat:0"]').click();
            check($('.sleep-band path') && $('.sleep-info').textContent.includes(unit(.72,'W')),'sleep overview');
          }
          const btn=$('[data-a="stat:3"]');
          btn.focus();btn.click();
          check(!$('.sleep-band')&&!$('.sleep-info'),'no sleep in chip');
          check($('.trackhead h2').textContent.includes(state.data.metrics[2]),'metric');
          check(document.activeElement===btn,'focus');
          $('.search').click();
          const input=$('dialog input');
          input.value=state.cs?'mereni':'history';input.dispatchEvent(new Event('input'));
          check($('dialog .tools-menu button'),'search');
          $('dialog').close();
          $('[data-a="range:1"]').click();
        }
        if(page===61){
          check($$('.past .spark').length===2,'comparison');
          $('[data-a="expand:1"]').click();
          check($('.chart .spark')&&plot.values.length===61,'expand');
          $('[data-a="collapse"]').click();
          check(!$('.chart'),'collapse');
        }
        if(page===11){
          check($$('.sleep-band').length===1 && $('.sleep-info').textContent.includes('6 min'),'sleep interval');
          const band=$('.sleep-band rect'), box=band.getBoundingClientRect();
          const opts={bubbles:true,clientX:box.left+box.width/2};
          band.dispatchEvent(new MouseEvent('click',opts));
          check(pin && !$('.vline').hidden && $('.vline').textContent.includes(unit(.72,'W')),'sleep pin');
          $('[data-a="peak"]').click();
          check(!pin,'clear interval');
          $('[data-a="peak"]').click();
          check(pin&&!$('.vline').hidden,'peak');
          $('[data-a="peak"]').click();
          check(!pin,'clear');
        }
        if(page===13)check($$('[role=switch]').length===(state.demo?0:2),'settings');
        send('ok');
      }catch(err){send('error '+err.message.slice(0,72))}
    });
    </script>"#);
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("UI test"),
            WS_POPUP,
            0,
            0,
            856,
            700,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        crate::window::check_fallback_cycle(hwnd.0);
        open(hwnd.0, &dir, doc.clone(), receive);
        close();
        assert!(!active());
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd.0) as i32;
        for width in [274, 375, 480, 660, 824, 1040, 1440] {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                width * dpi / 96,
                800 * dpi / 96,
                SWP_NOACTIVATE | SWP_NOMOVE,
            )
            .unwrap();
            open(hwnd.0, &dir, doc.clone(), receive);
            pump(ready);
            assert!(windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(
                hwnd.0,
                crate::view::FIND as i32
            )
            .is_null());
            for (lang, theme) in [(Lang::Cs, Theme::Dark), (Lang::En, Theme::Light)] {
                app.prefs.lang = lang;
                app.prefs.theme = theme;
                for page in [HOME, HOME, TESTS, CHART, APPS, SSD, SETTINGS] {
                    app.page = page;
                    REPLIES.with_borrow_mut(|v| v.clear());
                    // Exercise the regular controls without dispatching their system actions.
                    app.demo = false;
                    send(dashboard::snapshot(&app));
                    pump(|| {
                        REPLIES
                            .with_borrow(|v| v.iter().any(|s| s == "ok" || s.starts_with("error")))
                    });
                    let got = REPLIES.take();
                    assert_eq!(got.last().unwrap(), "ok", "{page} {lang:?} {width} {got:?}");
                    if page == HOME {
                        assert_eq!(got[0], "20");
                    }
                    if std::env::var_os("LP_CAPTURE").is_some()
                        && ((width == 824 && matches!(page, HOME | CHART | TESTS | SETTINGS))
                            || (page == CHART && lang == Lang::Cs && matches!(width, 375 | 1040))
                            || (page == HOME && lang == Lang::Cs && matches!(width, 480 | 1440)))
                    {
                        let start = Instant::now();
                        pump(|| start.elapsed() >= Duration::from_millis(290));
                        capture(&format!("{width}-{page}-{lang:?}"));
                    }
                }
            }
            close();
            assert!(!active() && controller().is_none());
        }
        // Use the browser PID of this test's private WebView only. Closing the
        // controller must actually release the runtime while Rust is still alive.
        open(hwnd.0, &dir, doc.clone(), receive);
        pump(ready);
        let mut pid = 0;
        controller()
            .unwrap()
            .CoreWebView2()
            .unwrap()
            .BrowserProcessId(&mut pid)
            .unwrap();
        use windows_sys::Win32::{
            Foundation::{CloseHandle, WAIT_OBJECT_0},
            System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
        };
        let browser = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        assert!(!browser.is_null());

        let mut preview = App::preview();
        preview.prefs.lang = Lang::En;
        crate::window::preview_sample(hwnd.0, &mut preview);
        assert!(!preview.history.is_empty() && !preview.storage_failed);
        assert_eq!(preview.history.len(), 1);
        assert_eq!(preview.last().stamp.len(), 19);
        REPLIES.with_borrow_mut(|v| v.clear());
        send(dashboard::snapshot(&preview));
        pump(|| REPLIES.with_borrow(|v| v.iter().any(|s| s == "ok" || s.starts_with("error"))));
        assert_eq!(REPLIES.take().last().unwrap(), "ok");
        close();
        pump(|| WaitForSingleObject(browser, 0) == WAIT_OBJECT_0);
        CloseHandle(browser);
        DestroyWindow(hwnd).unwrap();
    }
}
