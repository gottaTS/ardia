use gpui::{App, AppContext as _, AsyncApp, Context, IntoElement, ParentElement as _, QuitMode, Render, Styled as _, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, div, px, rgb, size};
use gpui_wgpu::{stress, wgpu};
use std::{sync::atomic::Ordering, time::{Duration, Instant}};
struct View { moving: bool, tick: usize }
impl Render for View {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.moving { self.tick += 1; window.request_animation_frame(); }
        let shift = if self.moving { (self.tick % 40) as f32 } else { 0. };
        div().size_full().bg(rgb(0x2060c0)).flex().gap(px(12.)).p(px(24.)).children((0..4).map(move |i| {
            div().w(px(120. + shift)).h(px(90.)).rounded(px(10.)).border_1().border_color(rgb(0xffffff)).bg(rgb(0xf0c040)).shadow_md()
                .child(div().underline().child(format!("Pane {i}")))
        }))
    }
}
fn open(cx: &mut AsyncApp, moving: bool) -> WindowHandle<View> {
    cx.update(|cx: &mut App| {
        let bounds = gpui::Bounds::centered(None, size(px(800.), px(500.)), cx);
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() }, |_, cx| cx.new(|_| View { moving, tick: 0 }))
    }).expect("a window")
}
async fn wait(cx: &AsyncApp, ms: u64) { cx.background_executor().timer(Duration::from_millis(ms)).await; }
fn close(window: WindowHandle<View>, cx: &mut AsyncApp) { window.update(cx, |_, window, _| window.remove_window()).expect("the window closes"); }
fn look(window: WindowHandle<View>, cx: &mut AsyncApp, look: WindowBackgroundAppearance) { window.update(cx, |_, window, _| window.set_background_appearance(look)).expect("the window restyles"); }
fn provoke() {
    let context = gpui_wgpu::wgpu_context().expect("a context");
    let device = unsafe { context.device.as_hal::<wgpu::hal::api::Vulkan>() }.expect("a Vulkan device");
    let (raw, queue) = (device.raw_device().clone(), device.raw_queue());
    let _ = unsafe { raw.create_buffer(&Default::default(), None) };
    std::thread::scope(|scope| for _ in 0..4 {
        scope.spawn(|| for _ in 0..4000 { let _ = unsafe { raw.queue_submit(queue, &[], Default::default()) }; });
    });
}
fn main() {
    stress::print_logs();
    let mode = std::env::var("STRESS_MODE").expect("a mode");
    gpui_platform::application().with_quit_mode(QuitMode::Explicit).run(move |cx: &mut App| {
        cx.spawn(async move |cx| {
            let mut code = 0;
            if mode == "windows" || mode == "provoke" {
                let base = open(cx, true);
                wait(cx, 1500).await;
                let delays: &[u64] = if mode == "provoke" { &[80] } else { &[0, 5, 20, 50, 100, 200, 350, 600] };
                for &delay in delays {
                    for restyle in [true, false] {
                        let window = open(cx, true);
                        wait(cx, delay).await;
                        if restyle {
                            look(window, cx, WindowBackgroundAppearance::Transparent);
                            wait(cx, 15).await;
                            look(window, cx, WindowBackgroundAppearance::Opaque);
                            wait(cx, delay).await;
                        }
                        close(window, cx);
                        wait(cx, 25).await;
                    }
                }
                close(base, cx);
                wait(cx, 300).await;
                if mode == "provoke" { provoke(); }
            } else {
                let expected: usize = std::env::var("STRESS_EXPECT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
                let window = open(cx, true);
                let at = Instant::now();
                wait(cx, 1500).await;
                while stress::RECOVERED.load(Ordering::SeqCst) < expected && at.elapsed() < Duration::from_secs(25) {
                    wait(cx, 50).await;
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
                if stress::RECOVERED.load(Ordering::SeqCst) < expected { code = 3; }
                wait(cx, 1200).await;
                window.update(cx, |view, _, cx| { view.moving = false; cx.notify(); }).expect("the window settles");
                wait(cx, 900).await;
                let grabbed = std::process::Command::new("sh").arg("-c").arg(std::env::var("STRESS_GRAB").expect("a grab command")).status();
                if !grabbed.is_ok_and(|status| status.success()) { eprintln!("STRESS no screenshot"); code = 4; }
                close(window, cx);
                wait(cx, 200).await;
            }
            eprintln!("STRESS done {}", stress::report());
            std::process::exit(code);
        }).detach();
    });
}
