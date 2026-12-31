use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

pub fn copy(text: &str) -> Result<(), &'static str> {
    let done = dispatch2::run_on_main(|_| unsafe {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        board.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
    });
    if done { Ok(()) } else { Err("the clipboard refused the text") }
}
