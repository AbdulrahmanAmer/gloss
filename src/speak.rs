//! The teacher's voice. The human voice (src/voice.rs) speaks when it is installed and works; else Windows speech
//! (SAPI) does, called from the window's own thread.
#[cfg(windows)]
mod sapi {
    use std::cell::RefCell;
    use windows::Win32::Media::Speech::{ISpVoice, SPF_ASYNC, SPF_PURGEBEFORESPEAK, SpVoice};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::HSTRING;

    thread_local! {
        static VOICE: RefCell<Option<ISpVoice>> = const { RefCell::new(None) };
    }

    /// Stops what is being said and says this instead. Returns at once; Windows speaks in the background.
    pub fn say(text: &str, rate: f32) -> Result<(), String> {
        VOICE.with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }
                let voice: ISpVoice = unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }.map_err(|e| e.message().to_string())?;
                *slot = Some(voice);
            }
            let Some(voice) = slot.as_ref() else { return Ok(()) };
            unsafe {
                let _ = voice.SetRate(((rate - 1.0) * 10.0).round().clamp(-10.0, 10.0) as i32);
                voice.Speak(&HSTRING::from(text), (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32, None).map_err(|e| e.message().to_string())
            }
        })
    }

    /// Stops the voice, when one has spoken before.
    pub fn hush() {
        let spoke = VOICE.with(|cell| cell.borrow().is_some());
        if spoke {
            let _ = say("", 1.0);
        }
    }
}

/// Says the text and returns at once. `rate` is for the Windows voice; the human voice has its own pace.
/// Ok(Some(why)): the human voice has just stopped for good, and the Windows voice spoke instead.
pub fn say(text: &str, rate: f32) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        if crate::voice::say(text) {
            return Ok(None);
        }
        let why = crate::voice::fault();
        sapi::say(text, rate).map(|()| why)
    }
    #[cfg(not(windows))]
    {
        let _ = (text, rate);
        Err("Speech needs Windows".into())
    }
}

pub fn hush() {
    #[cfg(windows)]
    {
        crate::voice::hush();
        sapi::hush();
    }
}
