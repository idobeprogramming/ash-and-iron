//! Hardware memory detection used to size streaming budgets to the machine:
//! dedicated VRAM of the GPU (Windows DXGI) and physical system RAM.
//!
//! wgpu does not expose VRAM size, so on Windows we ask DXGI directly through its stable
//! COM ABI (no extra crate). Every query fails soft: callers get `None` and use defaults.

/// Dedicated video memory in bytes of the adapter whose description best matches
/// `adapter_name` (falls back to the adapter with the most VRAM).
pub fn dedicated_vram_bytes(adapter_name: &str) -> Option<u64> {
    #[cfg(windows)]
    {
        win::dedicated_vram(adapter_name)
    }
    #[cfg(not(windows))]
    {
        let _ = adapter_name;
        None
    }
}

/// Total physical system memory in bytes.
pub fn total_system_ram_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        win::total_ram()
    }
    #[cfg(target_os = "linux")]
    {
        let txt = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = txt.lines().find(|l| l.starts_with("MemTotal:"))?;
        let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    // IDXGIFactory1 {770aae78-f26f-4dba-a829-253c83d1b387}
    const IID_IDXGI_FACTORY1: Guid = Guid {
        d1: 0x770a_ae78,
        d2: 0xf26f,
        d3: 0x4dba,
        d4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
    };

    #[repr(C)]
    struct DxgiAdapterDesc1 {
        description: [u16; 128],
        vendor_id: u32,
        device_id: u32,
        sub_sys_id: u32,
        revision: u32,
        dedicated_video_memory: usize,
        dedicated_system_memory: usize,
        shared_system_memory: usize,
        luid_low: u32,
        luid_high: i32,
        flags: u32,
    }

    const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
    const DXGI_ERROR_NOT_FOUND: i32 = 0x887A_0002u32 as i32;

    #[link(name = "dxgi")]
    extern "system" {
        fn CreateDXGIFactory1(riid: *const Guid, factory: *mut *mut c_void) -> i32;
    }

    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
    }

    // COM vtable slots (IUnknown 0-2, IDXGIObject 3-6, IDXGIFactory 7-11, IDXGIFactory1 12-13;
    // IDXGIAdapter 7-9, IDXGIAdapter1 10).
    const SLOT_RELEASE: usize = 2;
    const SLOT_ENUM_ADAPTERS1: usize = 12;
    const SLOT_GET_DESC1: usize = 10;

    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type EnumAdapters1Fn = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type GetDesc1Fn = unsafe extern "system" fn(*mut c_void, *mut DxgiAdapterDesc1) -> i32;

    unsafe fn slot(obj: *mut c_void, idx: usize) -> *const c_void {
        let vtbl = *(obj as *const *const *const c_void);
        *vtbl.add(idx)
    }

    unsafe fn release(obj: *mut c_void) {
        let f: ReleaseFn = std::mem::transmute(slot(obj, SLOT_RELEASE));
        f(obj);
    }

    pub fn dedicated_vram(adapter_name: &str) -> Option<u64> {
        let wanted = adapter_name.trim().to_lowercase();
        // SAFETY: standard DXGI COM calls; every interface obtained is released.
        unsafe {
            let mut factory: *mut c_void = std::ptr::null_mut();
            if CreateDXGIFactory1(&IID_IDXGI_FACTORY1, &mut factory) < 0 || factory.is_null() {
                return None;
            }
            let enum1: EnumAdapters1Fn = std::mem::transmute(slot(factory, SLOT_ENUM_ADAPTERS1));
            let mut best_match: Option<u64> = None;
            let mut best_any: Option<u64> = None;
            for i in 0..16u32 {
                let mut adapter: *mut c_void = std::ptr::null_mut();
                let hr = enum1(factory, i, &mut adapter);
                if hr == DXGI_ERROR_NOT_FOUND || hr < 0 || adapter.is_null() {
                    break;
                }
                let get_desc: GetDesc1Fn = std::mem::transmute(slot(adapter, SLOT_GET_DESC1));
                let mut desc: DxgiAdapterDesc1 = std::mem::zeroed();
                if get_desc(adapter, &mut desc) >= 0 && desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE == 0 {
                    let vram = desc.dedicated_video_memory as u64;
                    let len = desc.description.iter().position(|&c| c == 0).unwrap_or(128);
                    let name = String::from_utf16_lossy(&desc.description[..len]).to_lowercase();
                    if !wanted.is_empty() && (name.contains(&wanted) || wanted.contains(&name)) {
                        best_match = Some(best_match.map_or(vram, |b| b.max(vram)));
                    }
                    best_any = Some(best_any.map_or(vram, |b| b.max(vram)));
                }
                release(adapter);
            }
            release(factory);
            best_match.or(best_any).filter(|&v| v > 0)
        }
    }

    pub fn total_ram() -> Option<u64> {
        let mut st = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        // SAFETY: `st` is a correctly sized MEMORYSTATUSEX with `dwLength` set.
        let ok = unsafe { GlobalMemoryStatusEx(&mut st) };
        (ok != 0 && st.total_phys > 0).then_some(st.total_phys)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_queries_do_not_crash_and_are_plausible() {
        if let Some(ram) = super::total_system_ram_bytes() {
            assert!(ram >= 512 * 1024 * 1024);
        }
        if let Some(v) = super::dedicated_vram_bytes("") {
            assert!(v >= 64 * 1024 * 1024);
        }
    }
}
