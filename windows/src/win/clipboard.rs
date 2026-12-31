use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::core::Result;

pub fn copy(text: &str) -> Result<()> {
    const UNICODE_TEXT: u32 = 13;
    let text: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    // Another program may have the clipboard open for a moment.
    let mut tries = 0;
    while let Err(e) = unsafe { OpenClipboard(None) } {
        tries += 1;
        if tries == 20 {
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let done = unsafe {
        EmptyClipboard().and_then(|_| {
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
            std::ptr::copy_nonoverlapping(text.as_ptr(), GlobalLock(memory) as *mut u16, text.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))).map(|_| ()).inspect_err(|_| {
                let _ = GlobalFree(Some(memory));
            })
        })
    };
    let _ = unsafe { CloseClipboard() };
    done
}
