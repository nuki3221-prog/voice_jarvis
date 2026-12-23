// Two copies would both listen to the microphone and take Telegram messages from each other.

#[cfg(windows)]
pub fn acquire() -> bool {
    use winapi::shared::winerror::WAIT_TIMEOUT;
    use winapi::um::{synchapi::{CreateMutexW, WaitForSingleObject}, winbase::WAIT_FAILED};

    let name: Vec<u16> = "Local\\JarvisVoiceAssistant\0".encode_utf16().collect();
    // the handle stays open until the process ends
    let mutex = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if mutex.is_null() {
        return true;
    }
    // on a restart the previous copy is still closing
    let result = unsafe { WaitForSingleObject(mutex, 5000) };
    result != WAIT_TIMEOUT && result != WAIT_FAILED
}

#[cfg(not(windows))]
pub fn acquire() -> bool {
    true
}
