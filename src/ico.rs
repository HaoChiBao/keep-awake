use windows::core::Result;
use windows::Win32::Foundation::BOOL;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, LookupIconIdFromDirectoryEx, HICON, LR_DEFAULTCOLOR,
};

pub fn load(bytes: &[u8], px: i32) -> Result<HICON> {
    unsafe {
        let offset = LookupIconIdFromDirectoryEx(bytes.as_ptr(), BOOL(1), px, px, LR_DEFAULTCOLOR);
        if offset <= 0 || offset as usize >= bytes.len() {
            return Err(windows::core::Error::from_win32());
        }
        let image = &bytes[offset as usize..];
        CreateIconFromResourceEx(image, true, 0x0003_0000, px, px, LR_DEFAULTCOLOR)
    }
}
