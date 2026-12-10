use windows::Win32::Foundation::E_UNEXPECTED;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::core::Result;

/// Runs `work` on a thread of its own with a single-threaded COM apartment, which the shell needs; the caller's
/// thread may belong to a runtime. Every COM object has to be dropped when `work` returns.
pub(crate) fn in_apartment<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    let joined = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                // SAFETY: paired with CoUninitialize on this thread, after every COM object is dropped.
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                    .ok()?;
                let result = work();
                // SAFETY: balances the successful initialisation above.
                unsafe { CoUninitialize() };
                result
            })
            .join()
    });
    joined.unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}
