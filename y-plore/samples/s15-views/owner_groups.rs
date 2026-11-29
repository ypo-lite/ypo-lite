//! Way A: the control's own groups on a **virtual** list. Microsoft documents
//! this as unsupported; the control then asks an interface of ours, which is
//! **undocumented**, which item is in which group.
//!
//! Sources, read 2026-11-29 (the three agree on the interface's id and on the
//! order of its six methods):
//!
//! * Geoff Chappell,
//!   <https://www.geoffchappell.com/studies/windows/shell/comctl32/controls/listview/interfaces/iownerdatacallback.htm>
//!   (also the message that sets it, `0x10BB`);
//! * `UndocListView.h` of zodiacon/JobExplorer;
//! * `VirtualGroups.cs` of ObjectListView.
//!
//! None of them gives the steps that make the groups: those below are checked
//! by `check.rs` against the control of this machine.

// The interface's methods keep their own names.
#![allow(non_snake_case)]

use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Controls::{LVITEMINDEX, LVM_FIRST};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use windows::core::{HRESULT, IUnknown, IUnknown_Vtbl, Interface};
use windows_core::{implement, interface};

use crate::groups::Sections;

/// `LVM_SETOWNERDATACALLBACK`; `wParam` is the interface.
const LVM_SETOWNERDATACALLBACK: u32 = LVM_FIRST + 187;

const E_NOTIMPL: HRESULT = HRESULT(0x8000_4001_u32 as i32);
const E_INVALIDARG: HRESULT = HRESULT(0x8007_0057_u32 as i32);
const S_OK: HRESULT = HRESULT(0);

#[interface("44C09D56-8D3B-419D-A462-7B956B105B47")]
unsafe trait IOwnerDataCallback: IUnknown {
    unsafe fn GetItemPosition(&self, item: i32, position: *mut POINT) -> HRESULT;
    unsafe fn SetItemPosition(&self, item: i32, position: POINT) -> HRESULT;
    unsafe fn GetItemInGroup(&self, group: i32, in_group: i32, item: *mut i32) -> HRESULT;
    unsafe fn GetItemGroup(&self, item: i32, occurrence: i32, group: *mut i32) -> HRESULT;
    unsafe fn GetItemGroupCount(&self, item: i32, count: *mut i32) -> HRESULT;
    unsafe fn OnCacheHint(&self, first: LVITEMINDEX, last: LVITEMINDEX) -> HRESULT;
}

/// A copy of the sections' table: the control calls while it handles a
/// message of ours, when the spike's state may be in use. A group's id and
/// index are both its place in the table.
#[implement(IOwnerDataCallback)]
struct Callback {
    sections: Rc<Sections>,
}

impl IOwnerDataCallback_Impl for Callback_Impl {
    unsafe fn GetItemPosition(&self, _: i32, _: *mut POINT) -> HRESULT {
        E_NOTIMPL
    }

    unsafe fn SetItemPosition(&self, _: i32, _: POINT) -> HRESULT {
        E_NOTIMPL
    }

    unsafe fn GetItemInGroup(&self, group: i32, in_group: i32, item: *mut i32) -> HRESULT {
        let found = usize::try_from(group)
            .ok()
            .and_then(|at| self.sections.list.get(at))
            .zip(usize::try_from(in_group).ok())
            .filter(|(section, at)| *at < section.count);
        match found {
            Some((section, at)) if !item.is_null() => {
                // SAFETY: the control's out pointer, checked not null.
                unsafe { *item = (section.first + at) as i32 };
                S_OK
            }
            _ => E_INVALIDARG,
        }
    }

    unsafe fn GetItemGroup(&self, item: i32, _: i32, group: *mut i32) -> HRESULT {
        let found = usize::try_from(item)
            .ok()
            .and_then(|at| self.sections.of(at));
        match found {
            Some(found) if !group.is_null() => {
                // SAFETY: as above.
                unsafe { *group = found as i32 };
                S_OK
            }
            _ => E_INVALIDARG,
        }
    }

    unsafe fn GetItemGroupCount(&self, _: i32, count: *mut i32) -> HRESULT {
        if count.is_null() {
            return E_INVALIDARG;
        }
        // SAFETY: as above.
        unsafe { *count = 1 };
        S_OK
    }

    unsafe fn OnCacheHint(&self, _: LVITEMINDEX, _: LVITEMINDEX) -> HRESULT {
        S_OK
    }
}

/// The object given to the control. It must live as long as the control: it is
/// not known whether the control takes a reference of its own.
pub struct Registration {
    _callback: IOwnerDataCallback,
}

/// Gives `list` the table. Say the item count **before** and add the groups
/// **after**. `None`: the control answered no.
pub fn register(list: HWND, sections: Rc<Sections>) -> Option<Registration> {
    let callback: IOwnerDataCallback = Callback { sections }.into();
    // SAFETY: our own list; a live interface pointer of the expected kind,
    // which the registration keeps alive.
    let accepted = unsafe {
        SendMessageW(
            list,
            LVM_SETOWNERDATACALLBACK,
            Some(WPARAM(callback.as_raw() as usize)),
            Some(LPARAM(0)),
        )
    };
    (accepted.0 != 0).then_some(Registration {
        _callback: callback,
    })
}
