//! Budget checks run on a preparation thread, never in the frame loop.
use std::{
    mem::{size_of, zeroed},
    ptr::null_mut,
};
use winapi::{
    shared::{dxgi::*, dxgi1_4::*},
    um::sysinfoapi::*,
    Interface,
};

fn allowed(ram: u64, vram: u64, budget: u64, used: u64) -> bool {
    ram >= 3 << 30 && vram >= 3800 << 20 && budget.saturating_sub(used) >= 1 << 30
}
pub fn headroom() -> bool {
    unsafe {
        let mut ram: MEMORYSTATUSEX = zeroed();
        ram.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut ram) == 0 || ram.ullAvailPhys < 3 << 30 {
            return false;
        }
        let mut factory: *mut IDXGIFactory1 = null_mut();
        if CreateDXGIFactory1(&IDXGIFactory1::uuidof(), &mut factory as *mut _ as *mut _) < 0
            || factory.is_null()
        {
            return false;
        }
        let mut ok = false;
        for i in 0..16 {
            let mut adapter = null_mut();
            if (*factory).EnumAdapters1(i, &mut adapter) < 0 || adapter.is_null() {
                break;
            }
            let mut desc: DXGI_ADAPTER_DESC1 = zeroed();
            let mut v3: *mut IDXGIAdapter3 = null_mut();
            if (*adapter).GetDesc1(&mut desc) >= 0
                && desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE | DXGI_ADAPTER_FLAG_REMOTE) == 0
                && (*adapter).QueryInterface(&IDXGIAdapter3::uuidof(), &mut v3 as *mut _ as *mut _)
                    >= 0
                && !v3.is_null()
            {
                let mut info: DXGI_QUERY_VIDEO_MEMORY_INFO = zeroed();
                if (*v3).QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) >= 0
                    && info.CurrentUsage >= 128 << 20
                {
                    ok = allowed(
                        ram.ullAvailPhys,
                        desc.DedicatedVideoMemory as u64,
                        info.Budget,
                        info.CurrentUsage,
                    );
                    (*v3).Release();
                    (*adapter).Release();
                    break;
                }
                (*v3).Release();
            }
            (*adapter).Release();
        }
        (*factory).Release();
        ok
    }
}
#[test]
fn small_or_busy_adapters_use_one_world() {
    let gb = 1u64 << 30;
    assert!(allowed(8 * gb, 8 * gb, 7 * gb, 2 * gb));
    assert!(!allowed(2 * gb, 10 * gb, 9 * gb, 2 * gb));
    assert!(!allowed(16 * gb, 3 * gb, 5 * gb, gb));
    assert!(!allowed(16 * gb, 8 * gb, 7 * gb, 7 * gb));
    assert!(!allowed(16 * gb, 8 * gb, gb, 2 * gb));
}
