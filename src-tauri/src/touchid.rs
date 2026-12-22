//! Подтверждение действия отпечатком пальца (Touch ID) через системный
//! LocalAuthentication - без сторонних утилит. На Mac без Touch ID или без
//! настроенных отпечатков подтверждение не требуется (confirm возвращает true).

use std::ffi::{c_char, c_void, CString};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

type Id = *mut c_void;
type Sel = *mut c_void;

#[repr(C)]
struct BlockDescriptor {
    reserved: usize,
    size: usize,
}

#[repr(C)]
struct Block {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut Block, bool, Id),
    descriptor: *const BlockDescriptor,
}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    static _NSConcreteStackBlock: c_void;
}

static REPLY_TX: OnceLock<Mutex<Option<mpsc::Sender<bool>>>> = OnceLock::new();
static PROMPT_LOCK: Mutex<()> = Mutex::new(());

unsafe fn sel(name: &str) -> Sel {
    let c = CString::new(name).expect("селектор без нуля");
    sel_registerName(c.as_ptr())
}

unsafe fn send_ptr() -> *const c_void {
    let f: unsafe extern "C" fn() = objc_msgSend;
    f as *const c_void
}

unsafe fn class(name: &str) -> Id {
    let c = CString::new(name).expect("класс без нуля");
    objc_getClass(c.as_ptr())
}

unsafe fn alloc_init(class_name: &str) -> Id {
    let send: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(send_ptr());
    let obj = send(class(class_name), sel("alloc"));
    send(obj, sel("init"))
}

unsafe fn ns_string(text: &str) -> Id {
    let send: unsafe extern "C" fn(Id, Sel, *const c_char) -> Id = std::mem::transmute(send_ptr());
    let c = CString::new(text).unwrap_or_else(|_| CString::new("").unwrap());
    send(class("NSString"), sel("stringWithUTF8String:"), c.as_ptr())
}

unsafe extern "C" fn on_reply(_block: *mut Block, success: bool, _error: Id) {
    if let Some(slot) = REPLY_TX.get() {
        if let Ok(mut guard) = slot.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(success);
            }
        }
    }
}

/// Спросить Touch ID: true - подтверждено (или Touch ID недоступен),
/// false - пользователь отменил или отпечаток не принят.
pub fn confirm(reason: &str) -> bool {
    let Ok(_guard) = PROMPT_LOCK.lock() else { return false };
    // SAFETY: вызовы objc_msgSend с методами LAContext/NSString из SDK;
    // блок лежит на стеке до конца evaluatePolicy и копируется системой.
    unsafe {
        let ctx = alloc_init("LAContext");
        if ctx.is_null() {
            return true;
        }
        // LAPolicyDeviceOwnerAuthenticationWithBiometrics = 1.
        let can_eval: unsafe extern "C" fn(Id, Sel, usize, *mut Id) -> bool = std::mem::transmute(send_ptr());
        if !can_eval(ctx, sel("canEvaluatePolicy:error:"), 1, std::ptr::null_mut()) {
            return true;
        }
        let set_title: unsafe extern "C" fn(Id, Sel, Id) = std::mem::transmute(send_ptr());
        set_title(ctx, sel("setLocalizedFallbackTitle:"), ns_string(""));
        let (tx, rx) = mpsc::channel();
        *REPLY_TX
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(tx);
        let desc = BlockDescriptor { reserved: 0, size: std::mem::size_of::<Block>() };
        let block = Block {
            isa: std::ptr::addr_of!(_NSConcreteStackBlock),
            flags: 0,
            reserved: 0,
            invoke: on_reply,
            descriptor: &desc,
        };
        let eval: unsafe extern "C" fn(Id, Sel, usize, Id, *mut Block) = std::mem::transmute(send_ptr());
        let text = ns_string(reason);
        eval(
            ctx,
            sel("evaluatePolicy:localizedReason:reply:"),
            1,
            text,
            &block as *const Block as *mut Block,
        );
        let answer = rx.recv_timeout(Duration::from_secs(120));
        if let Some(slot) = REPLY_TX.get() {
            if let Ok(mut guard) = slot.lock() {
                guard.take();
            }
        }
        matches!(answer, Ok(true))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "живой тест: показывает окно Touch ID (нужно приложить палец)"]
    fn live_touchid_confirm() {
        let answer = super::confirm("Clod Helper просит подтвердить действие");
        println!("Touch ID: {answer}");
        assert!(answer, "Touch ID не подтверждён");
    }
}
