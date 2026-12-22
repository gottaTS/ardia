import pathlib, shutil, sys
src = pathlib.Path(sys.argv[1]); variant = sys.argv[2]; here = pathlib.Path(__file__).parent
def edit(name, pairs):
    p = src / name; s = p.read_text()
    for a, b in pairs:
        assert s.count(a) == 1, (variant, name, a, s.count(a)); s = s.replace(a, b)
    p.write_text(s)
shutil.copy(here / "stress_mod.rs", src / "stress.rs")
edit("gpui_wgpu.rs", [("mod wgpu_atlas;\n", "pub mod stress;\nmod wgpu_atlas;\n")])
renderer = [
    ("            let new_context = WgpuContext::new_rejecting_software(\n", "            let new_context = WgpuContext::new(\n"),
    ("            self.state = RendererState::Released;\n            *gpu_context.borrow_mut() = None;\n", "            let at = std::time::Instant::now();\n            let building = crate::stress::BUILDING.load(std::sync::atomic::Ordering::SeqCst);\n            self.state = RendererState::Released;\n            eprintln!(\"STRESS released the old device's resources in {:.1} ms, worker builds in flight {building}\", at.elapsed().as_secs_f64() * 1000.);\n            *gpu_context.borrow_mut() = None;\n"),
    ("        log::info!(\"GPU recovery complete\");\n", "        crate::stress::RECOVERED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);\n        eprintln!(\"STRESS recovery complete\");\n"),
]
if variant != "baseline":
    renderer += [
        ("        self.atlas.before_frame();\n", "        crate::stress::note(&crate::stress::FRAMES);\n        self.atlas.before_frame();\n"),
        ("        self.resources.pipelines = Self::create_pipelines_with(\n", "        crate::stress::note(&crate::stress::OPACITY);\n        self.resources.pipelines = Self::create_pipelines_with(\n"),
    ]
    drop = ("    fn drop(&mut self) {\n        self.stop.store(true, Ordering::Relaxed);\n", "    fn drop(&mut self) {\n        crate::stress::note(&crate::stress::CLOSES);\n        self.stop.store(true, Ordering::Relaxed);\n")
    if variant == "pushed":
        edit("fast/pipelines.rs", [drop, ("        BUILT.set(BUILT.get() + 1);\n        build()\n", "        BUILT.set(BUILT.get() + 1);\n        let _stress = crate::stress::enter();\n        build()\n")])
    else:
        edit("fast/deferred.rs", [drop])
        renderer += [("                count_build();\n", "                count_build();\n                let _stress = crate::stress::enter();\n")]
edit("wgpu_renderer.rs", renderer)

window = pathlib.Path("third_party/gpui/gpui_linux/src/linux/wayland/window.rs")
if window.exists() and "STRESS_RETRY_LOST" not in window.read_text():
    s = window.read_text(); a = "        if drew {\n            state.presentation = PresentationState::Presented;"
    assert s.count(a) == 1, "wayland window"
    window.write_text(s.replace(a, "        if drew && !(std::env::var_os(\"STRESS_RETRY_LOST\").is_some() && renderer.device_lost()) {\n            state.presentation = PresentationState::Presented;"))
