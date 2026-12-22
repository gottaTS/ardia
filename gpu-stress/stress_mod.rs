use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
pub static BUILDING: AtomicUsize = AtomicUsize::new(0);
pub static BUILDS: AtomicUsize = AtomicUsize::new(0);
pub static FRAMES: AtomicUsize = AtomicUsize::new(0);
pub static OPACITY: AtomicUsize = AtomicUsize::new(0);
pub static CLOSES: AtomicUsize = AtomicUsize::new(0);
pub static RECOVERED: AtomicUsize = AtomicUsize::new(0);
pub struct Active;
impl Drop for Active {
    fn drop(&mut self) { BUILDING.fetch_sub(1, SeqCst); }
}
fn on_worker() -> bool { std::thread::current().name() == Some("gpui pipelines") }
pub fn enter() -> Option<Active> {
    if !on_worker() { return None; }
    BUILDING.fetch_add(1, SeqCst);
    let active = Active;
    let n = BUILDS.fetch_add(1, SeqCst) + 1;
    if std::env::var("STRESS_PANIC_AT").ok().and_then(|at| at.parse().ok()) == Some(n) { panic!("injected worker panic in build {n}"); }
    Some(active)
}
pub fn note(counter: &AtomicUsize) {
    if BUILDING.load(SeqCst) > 0 && !on_worker() { counter.fetch_add(1, SeqCst); }
}
pub fn report() -> String {
    format!("worker_builds={} frames_during_build={} opacity_changes_during_build={} closes_during_build={} recovered={}", BUILDS.load(SeqCst), FRAMES.load(SeqCst), OPACITY.load(SeqCst), CLOSES.load(SeqCst), RECOVERED.load(SeqCst))
}
struct Print;
impl log::Log for Print {
    fn enabled(&self, _: &log::Metadata) -> bool { true }
    fn log(&self, record: &log::Record) { eprintln!("LOG {} {} {}", record.level(), record.target(), record.args()); }
    fn flush(&self) {}
}
pub fn print_logs() { let _ = log::set_logger(&Print); log::set_max_level(log::LevelFilter::Warn); }
