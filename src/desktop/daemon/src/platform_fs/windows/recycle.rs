//! Asks the shell to move one item to the recycle bin, and reports what it did.
//!
//! `IFileOperation` announces a delete that would not go to the bin (no bin on the volume, or the bin is
//! turned off): the sink below refuses it. An item that does not fit the bin is announced as recycled and
//! then destroyed; only the missing recycled item tells, and the caller must be ready for that.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use windows::Win32::Foundation::{E_ABORT, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_SHARING_VIOLATION_SRC, FOF_NO_CONNECTED_ELEMENTS,
    FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE,
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
    IShellItem, SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement};

use super::super::FsError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    Recycled,
    Destroyed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Outcome {
    #[default]
    NotReached,
    Refused,
    Done(Fate),
    Failed(HRESULT),
}

/// `path` must stay valid for the whole call: the caller holds its directories open without delete sharing.
pub(super) fn recycle(path: &Path) -> std::result::Result<Fate, FsError> {
    let path = HSTRING::from(path);
    // The shell needs a single-threaded apartment; the caller's thread may belong to a runtime.
    let outcome = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                // SAFETY: paired with CoUninitialize on this thread, after every COM object is dropped.
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
                    .ok()?;
                let outcome = run(&path);
                // SAFETY: balances the successful initialisation above.
                unsafe { CoUninitialize() };
                outcome
            })
            .join()
    });
    match outcome {
        Ok(Ok(Outcome::Done(fate))) => Ok(fate),
        Ok(Ok(Outcome::Refused | Outcome::NotReached)) => Err(FsError::TrashUnavailable),
        Ok(Ok(Outcome::Failed(code))) => Err(failure(code)),
        Ok(Err(e)) => Err(failure(e.code())),
        Err(_) => Err(FsError::Io(std::io::Error::other(
            "the recycle bin thread panicked",
        ))),
    }
}

fn run(path: &HSTRING) -> Result<Outcome> {
    let outcome = Rc::new(Cell::new(Outcome::NotReached));
    let sink: IFileOperationProgressSink = Sink {
        outcome: Rc::clone(&outcome),
    }
    .into();
    // SAFETY: plain COM calls in this thread's apartment; every argument outlives its call.
    let performed = unsafe {
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        operation.SetOwnerWindow(HWND::default())?;
        operation.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_EARLYFAILURE
                | FOF_NO_CONNECTED_ELEMENTS
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_SILENT,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(path, None)?;
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()
    };
    match (outcome.get(), performed) {
        (Outcome::NotReached, Err(e)) => Err(e),
        (reached, _) => Ok(reached),
    }
}

fn failure(code: HRESULT) -> FsError {
    match code {
        COPYENGINE_E_SHARING_VIOLATION_SRC => FsError::Locked,
        COPYENGINE_E_ACCESS_DENIED_SRC => FsError::PermissionDenied,
        other => super::nt::map_io(std::io::Error::from_raw_os_error(win32_code(other))),
    }
}

/// The Win32 code inside an `HRESULT_FROM_WIN32`, or the `HRESULT` itself.
fn win32_code(code: HRESULT) -> i32 {
    if code.0 as u32 & 0xFFFF_0000 == 0x8007_0000 {
        code.0 & 0xFFFF
    } else {
        code.0
    }
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    outcome: Rc<Cell<Outcome>>,
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0 {
            Ok(())
        } else {
            self.outcome.set(Outcome::Refused);
            Err(E_ABORT.into())
        }
    }

    fn PostDeleteItem(
        &self,
        _flags: u32,
        _item: Ref<IShellItem>,
        result: HRESULT,
        recycled: Ref<IShellItem>,
    ) -> Result<()> {
        if self.outcome.get() != Outcome::Refused {
            self.outcome.set(if result.is_err() {
                Outcome::Failed(result)
            } else if recycled.is_some() {
                Outcome::Done(Fate::Recycled)
            } else {
                Outcome::Done(Fate::Destroyed)
            });
        }
        Ok(())
    }

    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
