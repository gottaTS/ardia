mod host {
    use gpui::{App, QuitMode};
    use gpui_platform::{FdInterest, HostLoop, HostWatch, HostWaylandDisplay};
    use std::{
        cell::{Cell, RefCell},
        ffi::{CStr, c_int, c_void},
        os::fd::RawFd,
        ptr::NonNull,
        rc::Rc,
        time::{Duration, Instant},
    };
    type Call = unsafe extern "C" fn(*mut c_void) -> c_int;
    struct Display { raw: NonNull<c_void>, fd: RawFd, prepare_read: Call, read_events: Call, cancel_read: Call, dispatch_pending: Call, flush: Call }
    unsafe fn call(library: *mut c_void, name: &CStr) -> Call {
        let symbol = unsafe { libc::dlsym(library, name.as_ptr()) };
        assert!(!symbol.is_null(), "libwayland-client has no {name:?}");
        unsafe { std::mem::transmute::<*mut c_void, Call>(symbol) }
    }
    fn connect() -> Option<Display> {
        std::env::var_os("WAYLAND_DISPLAY")?;
        unsafe {
            let library = libc::dlopen(c"libwayland-client.so.0".as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
            assert!(!library.is_null(), "libwayland-client loads");
            let symbol = libc::dlsym(library, c"wl_display_connect".as_ptr());
            assert!(!symbol.is_null(), "wl_display_connect exists");
            let connect = std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const libc::c_char) -> *mut c_void>(symbol);
            let raw = NonNull::new(connect(std::ptr::null())).expect("the compositor accepts the host");
            let fd = call(library, c"wl_display_get_fd")(raw.as_ptr());
            Some(Display { raw, fd, prepare_read: call(library, c"wl_display_prepare_read"), read_events: call(library, c"wl_display_read_events"), cancel_read: call(library, c"wl_display_cancel_read"), dispatch_pending: call(library, c"wl_display_dispatch_pending"), flush: call(library, c"wl_display_flush") })
        }
    }
    type Watch = (u64, RawFd, bool, Rc<RefCell<Option<Box<dyn FnMut()>>>>);
    struct Loop {
        display: Option<Display>,
        dispatch: RefCell<Option<Box<dyn FnMut()>>>,
        dispatch_set: Cell<u64>,
        next: Cell<u64>,
        watches: RefCell<Vec<Watch>>,
        tasks: RefCell<Vec<(Instant, Box<dyn FnOnce()>)>>,
    }
    impl HostLoop for Loop {
        fn watch_fd(&self, fd: RawFd, interest: FdInterest, callback: Box<dyn FnMut()>) -> anyhow::Result<HostWatch> {
            let id = self.next.get() + 1;
            self.next.set(id);
            self.watches.borrow_mut().push((id, fd, interest == FdInterest::READABLE, Rc::new(RefCell::new(Some(callback)))));
            Ok(HostWatch(id))
        }
        fn unwatch(&self, watch: HostWatch) { self.watches.borrow_mut().retain(|(id, ..)| *id != watch.0); }
        fn post_task(&self, delay: Duration, task: Box<dyn FnOnce()>) { self.tasks.borrow_mut().push((Instant::now() + delay, task)); }
        fn request_quit(&self) {}
        fn wayland_display(&self) -> Option<HostWaylandDisplay> { self.display.as_ref().map(|display| unsafe { HostWaylandDisplay::new(display.raw) }) }
        fn set_display_dispatch(&self, dispatch: Option<Box<dyn FnMut()>>) {
            self.dispatch_set.set(self.dispatch_set.get() + 1);
            *self.dispatch.borrow_mut() = dispatch;
        }
    }
    impl Loop {
        fn dispatch(&self) {
            let set = self.dispatch_set.get();
            let taken = self.dispatch.borrow_mut().take();
            if let Some(mut dispatch) = taken {
                dispatch();
                if self.dispatch_set.get() == set { *self.dispatch.borrow_mut() = Some(dispatch); }
            }
        }
        fn turn(&self) {
            let now = Instant::now();
            let (due, later): (Vec<_>, Vec<_>) = self.tasks.borrow_mut().drain(..).partition(|(at, _)| *at <= now);
            self.tasks.borrow_mut().extend(later);
            for (_, task) in due { task(); }
            self.dispatch();
            let watches = self.watches.borrow().clone();
            let mut fds: Vec<libc::pollfd> = watches.iter().map(|(_, fd, reads, _)| libc::pollfd { fd: *fd, events: if *reads { libc::POLLIN } else { libc::POLLIN | libc::POLLOUT }, revents: 0 }).collect();
            if let Some(display) = &self.display {
                let raw = display.raw.as_ptr();
                unsafe {
                    while (display.prepare_read)(raw) != 0 { (display.dispatch_pending)(raw); }
                    (display.flush)(raw);
                }
                fds.push(libc::pollfd { fd: display.fd, events: libc::POLLIN, revents: 0 });
            }
            unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 4) };
            if let Some(display) = &self.display {
                let raw = display.raw.as_ptr();
                let readable = fds.last().is_some_and(|fd| fd.revents & libc::POLLIN != 0);
                unsafe {
                    if readable { (display.read_events)(raw); } else { (display.cancel_read)(raw); }
                    (display.dispatch_pending)(raw);
                }
                self.dispatch();
            }
            for (pollfd, (id, _, _, callback)) in fds.iter().zip(watches) {
                if pollfd.revents == 0 || !self.watches.borrow().iter().any(|(watched, ..)| *watched == id) { continue; }
                let taken = callback.borrow_mut().take();
                if let Some(mut ready) = taken {
                    ready();
                    *callback.borrow_mut() = Some(ready);
                }
            }
        }
    }
    pub fn run(start: impl FnOnce(&mut App) + 'static) {
        let host = Rc::new(Loop { display: connect(), dispatch: RefCell::default(), dispatch_set: Cell::default(), next: Cell::default(), watches: RefCell::default(), tasks: RefCell::default() });
        eprintln!("STRESS host loop, wayland display {}", host.display.is_some());
        let application = gpui_platform::attached_linux_application(host.clone()).expect("an attached app");
        let _app = application.with_quit_mode(QuitMode::Explicit).run_embedded(start);
        loop { host.turn(); }
    }
}
