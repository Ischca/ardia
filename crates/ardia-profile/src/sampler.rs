#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use crate::freeze::{self, Images, Range, RawStack, Registers, Sampler, Taken, Wait};
    use crate::record::now_ns;

    type Port = u32;
    type Kern = c_int;
    type PThread = *mut c_void;

    const KERN_SUCCESS: Kern = 0;
    const THREAD_BASIC_INFO: u32 = 3;
    const THREAD_BASIC_INFO_COUNT: u32 = 10;
    const FRAME_RECORD_BYTES: u64 = 16;
    const CTL_KERN: c_int = 1;
    const KERN_PROC: c_int = 14;
    const KERN_PROC_PID: c_int = 1;
    const PROC_BYTES: usize = 1024;
    const P_FLAG_OFFSET: usize = 32;
    const P_TRACED: u32 = 0x800;
    const MH_MAGIC_64: u32 = 0xfeed_facf;
    const LC_SEGMENT_64: u32 = 0x19;
    const LC_UUID: u32 = 0x1b;
    const HEADER_BYTES: usize = 32;
    const HEADER_COMMAND_COUNT: usize = 16;
    const COMMAND_SIZE: usize = 4;
    const SEGMENT_NAME: usize = 8;
    const SEGMENT_MEMORY_SIZE: usize = 32;
    const UUID_BYTES: usize = 8;
    const SUSPEND_COUNT: usize = 8;
    const RTLD_DEFAULT: *mut c_void = -2_isize as *mut c_void;

    #[cfg(target_arch = "aarch64")]
    mod arch {
        pub const FLAVOR: i32 = 6;
        pub const WORDS: usize = 34;
        pub const FP: usize = 29;
        pub const LR: usize = 30;
        pub const PC: usize = 32;
        pub const HAS_LR: bool = true;
    }

    #[cfg(target_arch = "x86_64")]
    mod arch {
        pub const FLAVOR: i32 = 4;
        pub const WORDS: usize = 21;
        pub const FP: usize = 6;
        pub const LR: usize = 0;
        pub const PC: usize = 16;
        pub const HAS_LR: bool = false;
    }

    unsafe extern "C" {
        static mach_task_self_: Port;
        fn pthread_self() -> PThread;
        fn pthread_mach_thread_np(thread: PThread) -> Port;
        fn pthread_get_stackaddr_np(thread: PThread) -> *mut c_void;
        fn pthread_get_stacksize_np(thread: PThread) -> usize;
        fn thread_suspend(thread: Port) -> Kern;
        fn thread_resume(thread: Port) -> Kern;
        fn thread_get_state(thread: Port, flavor: c_int, state: *mut u32, count: *mut u32) -> Kern;
        fn thread_info(thread: Port, flavor: u32, info: *mut i32, count: *mut u32) -> Kern;
        fn mach_vm_read_overwrite(
            task: Port,
            address: u64,
            size: u64,
            data: u64,
            out_size: *mut u64,
        ) -> Kern;
        fn sysctl(
            name: *mut c_int,
            name_length: u32,
            old: *mut c_void,
            old_length: *mut usize,
            new: *mut c_void,
            new_length: usize,
        ) -> c_int;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn _dyld_image_count() -> u32;
        fn _dyld_get_image_header(index: u32) -> *const c_void;
        fn _dyld_get_image_name(index: u32) -> *const c_char;
    }

    fn debugger_attached() -> bool {
        let mut name = [
            CTL_KERN,
            KERN_PROC,
            KERN_PROC_PID,
            std::process::id() as c_int,
        ];
        let mut info = [0_u8; PROC_BYTES];
        let mut size = PROC_BYTES;
        let status = unsafe {
            sysctl(
                name.as_mut_ptr(),
                name.len() as u32,
                info.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if status != 0 || size < P_FLAG_OFFSET + 4 {
            return true;
        }
        let flags = u32::from_ne_bytes([
            info[P_FLAG_OFFSET],
            info[P_FLAG_OFFSET + 1],
            info[P_FLAG_OFFSET + 2],
            info[P_FLAG_OFFSET + 3],
        ]);
        flags & P_TRACED != 0
    }

    fn read_frame_record(address: usize) -> Option<[u64; 2]> {
        let mut record = [0_u64; 2];
        let mut got = 0_u64;
        let status = unsafe {
            mach_vm_read_overwrite(
                mach_task_self_,
                address as u64,
                FRAME_RECORD_BYTES,
                record.as_mut_ptr() as u64,
                &mut got,
            )
        };
        (status == KERN_SUCCESS && got == FRAME_RECORD_BYTES).then_some(record)
    }

    unsafe fn read_at<T: Copy>(base: *const u8, offset: usize) -> T {
        unsafe { base.add(offset).cast::<T>().read_unaligned() }
    }

    unsafe fn text_range(header: *const u8) -> Option<Range> {
        if unsafe { read_at::<u32>(header, 0) } != MH_MAGIC_64 {
            return None;
        }
        let low = header as u64;
        let mut high = 0_u64;
        let mut uuid = None;
        let mut command = unsafe { header.add(HEADER_BYTES) };
        for _ in 0..unsafe { read_at::<u32>(header, HEADER_COMMAND_COUNT) } {
            let kind = unsafe { read_at::<u32>(command, 0) };
            let size = unsafe { read_at::<u32>(command, COMMAND_SIZE) };
            if size < 8 {
                break;
            }
            match kind {
                LC_SEGMENT_64 => {
                    let name = unsafe { read_at::<[u8; 16]>(command, SEGMENT_NAME) };
                    if name.starts_with(b"__TEXT\0") {
                        let memory = unsafe { read_at::<u64>(command, SEGMENT_MEMORY_SIZE) };
                        high = low.saturating_add(memory);
                    }
                }
                LC_UUID => uuid = Some(unsafe { read_at::<[u8; 16]>(command, UUID_BYTES) }),
                _ => {}
            }
            command = unsafe { command.add(size as usize) };
        }
        Some(Range {
            low,
            high,
            uuid: uuid?,
        })
        .filter(|range| range.high > range.low)
    }

    fn shared_cache() -> Option<Range> {
        type RangeFn = unsafe extern "C" fn(*mut usize) -> *const c_void;
        type UuidFn = unsafe extern "C" fn(*mut u8) -> bool;
        let range = unsafe { dlsym(RTLD_DEFAULT, c"_dyld_get_shared_cache_range".as_ptr()) };
        let uuid = unsafe { dlsym(RTLD_DEFAULT, c"_dyld_get_shared_cache_uuid".as_ptr()) };
        if range.is_null() || uuid.is_null() {
            return None;
        }
        let range = unsafe { std::mem::transmute::<*mut c_void, RangeFn>(range) };
        let uuid = unsafe { std::mem::transmute::<*mut c_void, UuidFn>(uuid) };
        let mut length = 0_usize;
        let low = unsafe { range(&mut length) } as u64;
        let mut bytes = [0_u8; 16];
        let found = low != 0 && length != 0 && unsafe { uuid(bytes.as_mut_ptr()) };
        found.then(|| Range {
            low,
            high: low.saturating_add(length as u64),
            uuid: bytes,
        })
    }

    fn load_images() -> Images {
        let mut images = Images::default();
        for index in 0..unsafe { _dyld_image_count() } {
            let header = unsafe { _dyld_get_image_header(index) }.cast::<u8>();
            let name = unsafe { _dyld_get_image_name(index) };
            if header.is_null() || name.is_null() {
                continue;
            }
            let path = unsafe { CStr::from_ptr(name) }.to_bytes();
            let base = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
            let slot = if index == 0 {
                &mut images.ardia
            } else if base == b"Chromium Framework" {
                &mut images.chromium
            } else {
                continue;
            };
            *slot = unsafe { text_range(header) };
        }
        images.system = shared_cache();
        images
    }

    struct MainThread {
        port: Port,
        low: usize,
        high: usize,
        image_count: u32,
    }

    impl MainThread {
        fn current() -> Option<Self> {
            let thread = unsafe { pthread_self() };
            let high = unsafe { pthread_get_stackaddr_np(thread) } as usize;
            let size = unsafe { pthread_get_stacksize_np(thread) };
            let port = unsafe { pthread_mach_thread_np(thread) };
            (high != 0 && size != 0 && size <= high && port != 0).then_some(MainThread {
                port,
                low: high - size,
                high,
                image_count: 0,
            })
        }

        fn refresh_images(&mut self) {
            let count = unsafe { _dyld_image_count() };
            if count != self.image_count {
                self.image_count = count;
                freeze::set_images(load_images());
            }
        }

        fn walk(&self, state: &[u64; arch::WORDS], out: &mut RawStack) {
            let registers = Registers {
                pc: state[arch::PC],
                lr: if arch::HAS_LR { state[arch::LR] } else { 0 },
                fp: state[arch::FP] as usize,
            };
            freeze::walk(&registers, self.low..self.high, read_frame_record, out);
        }

        fn sample(&self, out: &mut RawStack) -> bool {
            if self.port == unsafe { pthread_mach_thread_np(pthread_self()) } {
                return false;
            }
            let mut info = [0_i32; THREAD_BASIC_INFO_COUNT as usize];
            let mut info_count = THREAD_BASIC_INFO_COUNT;
            let described = unsafe {
                thread_info(
                    self.port,
                    THREAD_BASIC_INFO,
                    info.as_mut_ptr(),
                    &mut info_count,
                )
            };
            if described != KERN_SUCCESS || info[SUSPEND_COUNT] > 0 {
                return false;
            }
            if unsafe { thread_suspend(self.port) } != KERN_SUCCESS {
                return false;
            }
            let mut state = [0_u64; arch::WORDS];
            let mut words = (arch::WORDS * 2) as u32;
            let read = unsafe {
                thread_get_state(
                    self.port,
                    arch::FLAVOR,
                    state.as_mut_ptr().cast(),
                    &mut words,
                )
            };
            if read == KERN_SUCCESS {
                self.walk(&state, out);
            }
            unsafe { thread_resume(self.port) };
            out.len() > 0
        }
    }

    impl Sampler for MainThread {
        fn take(&mut self, out: &mut RawStack) -> Taken {
            if debugger_attached() {
                return Taken::Declined;
            }
            self.refresh_images();
            if self.sample(out) {
                Taken::Stack
            } else {
                Taken::Missed
            }
        }
    }

    fn watch(main: &mut MainThread) {
        while !crate::STOPPING.load(Ordering::Acquire) {
            match freeze::turn(now_ns(), main) {
                Wait::Until(at) => {
                    std::thread::park_timeout(Duration::from_nanos(at.saturating_sub(now_ns())));
                }
                Wait::Idle(done) => {
                    if !freeze::disarm(done) {
                        std::thread::park();
                    }
                }
            }
        }
    }

    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn start() -> bool {
        if STARTED.swap(true, Ordering::AcqRel) {
            return false;
        }
        let Some(mut main) = MainThread::current() else {
            return false;
        };
        let spawned = std::thread::Builder::new()
            .name("ardia-freeze-watch".into())
            .spawn(move || watch(&mut main));
        match spawned {
            Ok(handle) => {
                freeze::begin_watching(handle.thread().clone());
                true
            }
            Err(problem) => {
                log::warn!("freezes can't be sampled: {problem}");
                false
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub fn start() -> bool {
    mac::start()
}

#[cfg(not(target_os = "macos"))]
pub fn start() -> bool {
    false
}
