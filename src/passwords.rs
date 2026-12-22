use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};
use webview2_com::{
    take_pwstr, ClearBrowsingDataCompletedHandler, WebMessageReceivedEventHandler,
};
use windows::core::Interface;
use windows_sys::Win32::Foundation::{GlobalFree, LocalFree, HGLOBAL, HLOCAL};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, CryptProtectData, CryptUnprotectData, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
};

const VAULT_FILE: &str = "vault.dat";
const VAULT_INVALID_FILE: &str = "vault.invalid.dat";
const VAULT_ENTROPY: &[u8] = b"AvelloNative-Vault-v1";
const CF_UNICODETEXT_FMT: u32 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Passwords,
    Forms,
}
impl Kind {
    fn mask(self) -> COREWEBVIEW2_BROWSING_DATA_KINDS {
        match self {
            Self::Passwords => COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
            Self::Forms => COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
        }
    }
    fn question(self) -> &'static str {
        match self {
            Self::Passwords => "Удалить все сохранённые пароли из локального хранилища Avello и профиля WebView2? Восстановить их будет невозможно. Данные обычных форм останутся.",
            Self::Forms => "Удалить все данные автозаполнения обычных форм в Avello, включая адреса и телефоны? Отменить действие нельзя. Пароли останутся.",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    pub id: u64,
    pub origin: String,
    pub host: String,
    pub username: String,
    pub password: String,
    pub updated: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct VaultData {
    pub version: u32,
    pub next_id: u64,
    pub entries: Vec<Credential>,
}
impl Default for VaultData {
    fn default() -> Self {
        Self {
            version: 1,
            next_id: 1,
            entries: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Offer {
    pub tab_id: u64,
    pub origin: String,
    pub host: String,
    pub username: String,
    pub password: String,
    pub update: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageMsg {
    Ready,
    Submit { username: String, password: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelRow {
    AddButton,
    GenerateButton,
    Section(&'static str),
    Entry { id: u64, matching: bool },
    TogglePasswords,
    ToggleForms,
    ClearPasswords,
    ClearForms,
    ImportCsv,
    ExportCsv,
    Status(String),
}

#[derive(Default)]
pub struct Manager {
    pub pending: Option<Kind>,
    // Keep a temporary WebView alive only for clearing an otherwise idle profile.
    temporary: Option<WebView>,
    pub unavailable: bool,
    pub vault: VaultData,
    pub vault_error: bool,
    pub offer: Option<Offer>,
    pub revealed: Option<u64>,
    pub search_edit: HWND,
    pub query: String,
    pub clipboard_seq: Option<u32>,
    nonces: HashMap<u64, String>,
    autofilled: HashMap<u64, String>,
}

impl Manager {
    pub fn new(vault: VaultData, vault_error: bool, search_edit: HWND) -> Self {
        Self {
            vault,
            vault_error,
            search_edit,
            ..Default::default()
        }
    }
    pub fn set_nonce(&mut self, tab_id: u64, nonce: String) {
        self.nonces.insert(tab_id, nonce);
    }
    pub fn clear_autofilled(&mut self, tab_id: u64) {
        self.autofilled.remove(&tab_id);
    }
    pub fn on_tab_closed(&mut self, tab_id: u64) {
        self.nonces.remove(&tab_id);
        self.autofilled.remove(&tab_id);
        if self.offer.as_ref().is_some_and(|o| o.tab_id == tab_id) {
            self.offer = None;
        }
    }
    pub fn has_match(&self, url: &str) -> bool {
        let Some((origin, _)) = origin_of(url) else {
            return false;
        };
        self.vault.entries.iter().any(|e| e.origin == origin)
    }
    pub fn entry(&self, id: u64) -> Option<&Credential> {
        self.vault.entries.iter().find(|e| e.id == id)
    }
    pub fn env(&self) -> Option<ICoreWebView2Environment> {
        self.temporary.as_ref().map(|v| v.environment())
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn build_origin(u: &url::Url) -> Option<(String, String)> {
    if !matches!(u.scheme(), "http" | "https")
        || !u.has_host()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let origin = match u.port() {
        Some(port) => format!("{}://{}:{}", u.scheme(), host, port),
        None => format!("{}://{}", u.scheme(), host),
    };
    Some((origin, host))
}

/// Normalizes a live HTTP/HTTPS URL into its canonical `(origin, host)` pair.
pub fn origin_of(url: &str) -> Option<(String, String)> {
    if !allowed(url) {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    build_origin(&u)
}

/// Normalizes user-entered site text (with optional scheme) into `(origin, host)`.
pub fn normalize_origin(input: &str) -> Option<(String, String)> {
    let s = input.trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return None;
    }
    let candidate = if s.contains("://") {
        s.to_string()
    } else {
        let host_part = s
            .split('/')
            .next()
            .unwrap_or_default()
            .split(':')
            .next()
            .unwrap_or_default();
        let scheme = if host_part.eq_ignore_ascii_case("localhost")
            || host_part == "127.0.0.1"
            || s.starts_with("[::1]")
        {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{s}")
    };
    let u = url::Url::parse(&candidate).ok()?;
    build_origin(&u)
}

fn zeroize(buf: &mut [u8]) {
    for b in buf {
        unsafe {
            std::ptr::write_volatile(b, 0);
        }
    }
}

fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, ()> {
    protect_local(plain, VAULT_ENTROPY, "AvelloVault")
}

pub(crate) fn protect_local(plain: &[u8], context: &[u8], label: &str) -> Result<Vec<u8>, ()> {
    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).map_err(|_| ())?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut entropy = CRYPT_INTEGER_BLOB {
        cbData: context.len() as u32,
        pbData: context.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if CryptProtectData(
            &mut in_blob,
            wide(label).as_ptr(),
            &mut entropy,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) == 0
        {
            return Err(());
        }
        let out = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        LocalFree(out_blob.pbData as HLOCAL);
        Ok(out)
    }
}

fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, ()> {
    unprotect_local(cipher, VAULT_ENTROPY)
}

pub(crate) fn unprotect_local(cipher: &[u8], context: &[u8]) -> Result<Vec<u8>, ()> {
    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|_| ())?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut entropy = CRYPT_INTEGER_BLOB {
        cbData: context.len() as u32,
        pbData: context.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if CryptUnprotectData(
            &mut in_blob,
            null_mut(),
            &mut entropy,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        ) == 0
        {
            return Err(());
        }
        let slice = std::slice::from_raw_parts_mut(out_blob.pbData, out_blob.cbData as usize);
        let plain = slice.to_vec();
        zeroize(slice);
        LocalFree(out_blob.pbData as HLOCAL);
        Ok(plain)
    }
}

/// Loads and decrypts the DPAPI-protected credential vault from `dir/vault.dat`.
pub fn load_vault(dir: &Path) -> (VaultData, bool) {
    let file = dir.join(VAULT_FILE);
    let Ok(bytes) = fs::read(&file) else {
        return (VaultData::default(), false);
    };
    let Ok(mut plain) = dpapi_unprotect(&bytes) else {
        let _ = fs::copy(&file, dir.join(VAULT_INVALID_FILE));
        return (VaultData::default(), true);
    };
    let parsed = serde_json::from_slice::<VaultData>(&plain);
    zeroize(&mut plain);
    match parsed {
        Ok(mut v) => {
            if v.version == 0 {
                v.version = 1;
            }
            v.entries.retain(|e| {
                origin_of(&e.origin).is_some()
                    && !e.password.is_empty()
                    && e.password.len() <= 512
                    && e.username.len() <= 256
            });
            let max_id = v.entries.iter().map(|e| e.id).max().unwrap_or(0);
            if v.next_id <= max_id {
                v.next_id = max_id + 1;
            }
            (v, false)
        }
        Err(_) => {
            let _ = fs::copy(&file, dir.join(VAULT_INVALID_FILE));
            (VaultData::default(), true)
        }
    }
}

/// Encrypts and atomically writes the credential vault to `dir/vault.dat`.
pub fn save_vault(dir: &Path, vault: &VaultData) -> std::io::Result<()> {
    use std::io::Write;
    let mut plain = serde_json::to_vec(vault)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let encrypted = dpapi_protect(&plain);
    zeroize(&mut plain);
    let encrypted =
        encrypted.map_err(|_| std::io::Error::other("DPAPI CryptProtectData failed"))?;
    let dest = dir.join(VAULT_FILE);
    let temp = dest.with_extension("tmp");
    let mut out = fs::File::create(&temp)?;
    out.write_all(&encrypted)?;
    out.sync_all()?;
    drop(out);
    fs::rename(temp, dest)
}

pub(crate) fn upsert_credential(
    vault: &mut VaultData,
    origin: String,
    host: String,
    username: String,
    password: String,
    edit_id: Option<u64>,
) -> bool {
    let updated = now_unix();
    if let Some(id) = edit_id {
        if let Some(entry) = vault.entries.iter_mut().find(|e| e.id == id) {
            entry.origin = origin;
            entry.host = host;
            entry.username = username;
            entry.password = password;
            entry.updated = updated;
            return true;
        }
    }
    if let Some(entry) = vault
        .entries
        .iter_mut()
        .find(|e| e.origin == origin && e.username == username)
    {
        entry.password = password;
        entry.updated = updated;
        return true;
    }
    let id = vault.next_id.max(1);
    vault.next_id = id + 1;
    vault.entries.push(Credential {
        id,
        origin,
        host,
        username,
        password,
        updated,
    });
    false
}

fn random_bytes(buf: &mut [u8]) -> bool {
    unsafe {
        BCryptGenRandom(
            null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        ) >= 0
    }
}

fn random_index(bound: usize) -> usize {
    static FALLBACK_CTR: AtomicU64 = AtomicU64::new(1);
    if bound <= 1 {
        return 0;
    }
    let bound_u64 = bound as u64;
    let limit = u64::MAX - (u64::MAX % bound_u64);
    let mut raw = [0u8; 8];
    for _ in 0..32 {
        if random_bytes(&mut raw) {
            let v = u64::from_le_bytes(raw);
            if v < limit {
                return (v % bound_u64) as usize;
            }
        }
    }
    let t = now_unix().wrapping_mul(6364136223846793005);
    let c = FALLBACK_CTR.fetch_add(1, Ordering::Relaxed);
    ((t ^ c) % bound_u64) as usize
}

/// Generates a 128-bit random hex nonce for WebView2 IPC verification.
pub fn random_nonce() -> String {
    let mut bytes = [0u8; 16];
    if !random_bytes(&mut bytes) {
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = random_index(256) as u8 ^ (i as u8);
        }
    }
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Generates a cryptographically random password containing all 4 character classes.
pub fn generate_password(len: usize) -> String {
    const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGITS: &[u8] = b"23456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*-_+=?";
    const ALL: &[u8] =
        b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%^&*-_+=?";

    let target = len.clamp(12, 64);
    let mut chars = Vec::with_capacity(target);
    for set in [LOWER, UPPER, DIGITS, SYMBOLS] {
        chars.push(set[random_index(set.len())]);
    }
    while chars.len() < target {
        chars.push(ALL[random_index(ALL.len())]);
    }
    for i in (1..chars.len()).rev() {
        let j = random_index(i + 1);
        chars.swap(i, j);
    }
    String::from_utf8(chars).unwrap_or_default()
}

/// Copies UTF-16 text to the Windows clipboard and returns its sequence number.
pub fn copy_to_clipboard(h: HWND, text: &str) -> Option<u32> {
    let utf16: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let bytes = utf16.len().checked_mul(std::mem::size_of::<u16>())?;
    unsafe {
        if OpenClipboard(h) == 0 {
            return None;
        }
        if EmptyClipboard() == 0 {
            CloseClipboard();
            return None;
        }
        let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return None;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return None;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
        GlobalUnlock(hmem);
        if SetClipboardData(CF_UNICODETEXT_FMT, hmem).is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return None;
        }
        CloseClipboard();
        Some(GetClipboardSequenceNumber())
    }
}

/// Clears the clipboard only if its sequence number still matches `expected_seq`.
pub fn maybe_clear_clipboard(h: HWND, expected_seq: &mut Option<u32>) -> bool {
    let Some(seq) = expected_seq.take() else {
        return false;
    };
    unsafe {
        if GetClipboardSequenceNumber() != seq {
            return false;
        }
        if OpenClipboard(h) == 0 {
            return false;
        }
        let cleared = EmptyClipboard() != 0;
        CloseClipboard();
        cleared
    }
}

/// Builds the initialization script with an injected closure-scoped nonce.
pub fn init_script(nonce: &str) -> String {
    let escaped = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into());
    include_str!("autofill.js").replace("__AVELLO_NONCE__", &escaped)
}

/// Attaches the WebView2 WebMessage listener to receive login-form events.
pub fn attach_ipc(view: &WebView, h: HWND, tab_id: u64, nonce: String) {
    unsafe {
        if let Ok(settings) = view.webview().Settings() {
            let _ = settings.SetIsWebMessageEnabled(true);
        }
        let mut token = 0;
        let _ = view.webview().add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut src = windows::core::PWSTR::null();
                if args.Source(&mut src).is_err() {
                    return Ok(());
                }
                let source = take_pwstr(src);
                let mut raw = windows::core::PWSTR::null();
                if args.TryGetWebMessageAsString(&mut raw).is_err() {
                    return Ok(());
                }
                let text = take_pwstr(raw);
                let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
                    return Ok(());
                };
                if val.get("n").and_then(|v| v.as_str()) != Some(nonce.as_str()) {
                    return Ok(());
                }
                match val.get("t").and_then(|v| v.as_str()) {
                    Some("firstFrame") => send(h, Event::FirstFrame(tab_id)),
                    Some("ready") => send(h, Event::VaultMessage(tab_id, source, PageMsg::Ready)),
                    Some("submit") => {
                        let username = val
                            .get("u")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .trim()
                            .to_string();
                        let password = val
                            .get("p")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if !password.is_empty()
                            && password.len() <= 512
                            && username.len() <= 256
                        {
                            send(
                                h,
                                Event::VaultMessage(
                                    tab_id,
                                    source,
                                    PageMsg::Submit { username, password },
                                ),
                            );
                        }
                    }
                    _ => {}
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

/// Builds a self-contained JS snippet that fills login fields on the active page.
pub fn fill_script(username: &str, password: &str) -> String {
    let u = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into());
    let p = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(()=>{{
const U={u},P={p};
const vis=e=>e&&e.isConnected&&!e.disabled&&e.type!=='hidden'&&e.getClientRects().length>0&&getComputedStyle(e).visibility!=='hidden';
const passes=Array.from(document.querySelectorAll('input[type="password"]')).filter(vis);
const pass=passes.find(e=>e===document.activeElement)||passes[0];
if(!pass)return false;
const setVal=(el,v)=>{{
 const d=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');
 if(d&&d.set)d.set.call(el,v);else el.value=v;
 el.dispatchEvent(new Event('input',{{bubbles:true}}));
 el.dispatchEvent(new Event('change',{{bubbles:true}}));
}};
if(U){{
 const scope=pass.form||pass.closest('form,main,section,dialog,[role="dialog"]')||document;
 const ins=Array.from(scope.querySelectorAll('input')).filter(e=>vis(e)&&e!==pass&&['email','text','tel',''].includes((e.type||'text').toLowerCase()));
 const bef=ins.filter(e=>(e.compareDocumentPosition(pass)&Node.DOCUMENT_POSITION_FOLLOWING)!==0);
 const cand=bef.length?bef:ins;
 let best=null,bs=-1;
 for(let i=0;i<cand.length;i++){{
  const e=cand[i],ac=(e.autocomplete||'').toLowerCase(),tp=(e.type||'').toLowerCase();
  const m=`${{e.name||''}} ${{e.id||''}} ${{e.placeholder||''}} ${{e.getAttribute('aria-label')||''}}`;
  let s=i;
  if(ac.includes('username')||ac.includes('email'))s+=100;
  if(tp==='email')s+=80;
  if(/user|login|email|mail|account|phone|nick/i.test(m))s+=50;
  if(s>bs){{bs=s;best=e;}}
 }}
 if(best)setVal(best,U);
}}
setVal(pass,P);
return true;
}})()"#
    )
}

/// Evaluates the autofill script on a WebView.
pub fn fill_tab(view: &WebView, username: &str, password: &str) -> bool {
    view.evaluate_script(&fill_script(username, password)).is_ok()
}

pub fn configure(view: &WebView, passwords: bool, forms: bool) -> windows::core::Result<()> {
    unsafe {
        let settings = view
            .webview()
            .Settings()?
            .cast::<ICoreWebView2Settings4>()?;
        settings.SetIsPasswordAutosaveEnabled(passwords)?;
        settings.SetIsGeneralAutofillEnabled(forms)?;
        let mut p = Default::default();
        let mut f = Default::default();
        settings.IsPasswordAutosaveEnabled(&mut p)?;
        settings.IsGeneralAutofillEnabled(&mut f)?;
        if p.as_bool() != passwords || f.as_bool() != forms {
            return Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_FAIL,
            ));
        }
    }
    Ok(())
}

fn clear(view: &WebView, kind: Kind, h: HWND) -> windows::core::Result<()> {
    unsafe {
        let profile = view
            .webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile2>()?;
        profile.ClearBrowsingData(
            kind.mask(),
            &ClearBrowsingDataCompletedHandler::create(Box::new(move |status| {
                send(h, Event::Cleared(kind, status.is_ok()));
                Ok(())
            })),
        )
    }
}

struct DlgState {
    bg: HBRUSH,
    field_bg: HBRUSH,
    ink: u32,
    dim: u32,
    field: u32,
    font: HFONT,
    edit_site: HWND,
    edit_user: HWND,
    edit_pass: HWND,
    btn_reveal: HWND,
    revealed: bool,
    done: bool,
    result: Option<(String, String, String, String)>,
}

const ID_SITE: usize = 101;
const ID_USER: usize = 102;
const ID_PASS: usize = 103;
const ID_REVEAL: usize = 104;
const ID_GEN: usize = 105;

unsafe fn edit_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn dlg_proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(h, m, w, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut DlgState;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let st = &mut *ptr;
    match m {
        WM_CTLCOLORDLG => return st.bg as isize,
        WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(st.dim));
            SetBkMode(dc, TRANSPARENT as i32);
            return st.bg as isize;
        }
        WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(st.ink));
            SetBkColor(dc, rgb(st.field));
            return st.field_bg as isize;
        }
        WM_COMMAND => {
            let id = w & 0xffff;
            match id {
                ID_REVEAL => {
                    st.revealed = !st.revealed;
                    SendMessageW(
                        st.edit_pass,
                        EM_SETPASSWORDCHAR,
                        if st.revealed { 0 } else { 0x25cf },
                        0,
                    );
                    SetWindowTextW(
                        st.btn_reveal,
                        wide(if st.revealed { "Скрыть" } else { "Показать" }).as_ptr(),
                    );
                    InvalidateRect(st.edit_pass, null(), 1);
                    return 0;
                }
                ID_GEN => {
                    let pwd = generate_password(18);
                    SetWindowTextW(st.edit_pass, wide(&pwd).as_ptr());
                    st.revealed = true;
                    SendMessageW(st.edit_pass, EM_SETPASSWORDCHAR, 0, 0);
                    SetWindowTextW(st.btn_reveal, wide("Скрыть").as_ptr());
                    InvalidateRect(st.edit_pass, null(), 1);
                    return 0;
                }
                1 /* IDOK */ => {
                    let site = edit_text(st.edit_site);
                    let Some((origin, host)) = normalize_origin(&site) else {
                        MessageBoxW(
                            h,
                            wide("Укажите корректный адрес сайта (например, https://example.com).").as_ptr(),
                            wide("Avello · Пароль").as_ptr(),
                            MB_OK | MB_ICONWARNING,
                        );
                        SetFocus(st.edit_site);
                        return 0;
                    };
                    let user = edit_text(st.edit_user).trim().to_string();
                    if user.len() > 256 {
                        MessageBoxW(
                            h,
                            wide("Логин слишком длинный (максимум 256 символов).").as_ptr(),
                            wide("Avello · Пароль").as_ptr(),
                            MB_OK | MB_ICONWARNING,
                        );
                        SetFocus(st.edit_user);
                        return 0;
                    }
                    let pass = edit_text(st.edit_pass);
                    if pass.is_empty() || pass.len() > 512 {
                        MessageBoxW(
                            h,
                            wide("Введите пароль длиной от 1 до 512 символов.").as_ptr(),
                            wide("Avello · Пароль").as_ptr(),
                            MB_OK | MB_ICONWARNING,
                        );
                        SetFocus(st.edit_pass);
                        return 0;
                    }
                    st.result = Some((origin, host, user, pass));
                    st.done = true;
                    return 0;
                }
                2 /* IDCANCEL */ => {
                    st.done = true;
                    return 0;
                }
                _ => {}
            }
        }
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn prompt_entry(
    parent: HWND,
    prefs: &Prefs,
    existing: Option<&Credential>,
    default_origin: Option<&str>,
) -> Option<(String, String, String, String)> {
    static CLASS_ONCE: Once = Once::new();
    let cls = wide("AvelloPasswordDialog");
    unsafe {
        let instance = GetModuleHandleW(null());
        CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(dlg_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        });
        let dpi = GetDpiForWindow(parent).max(96) as f32 / 96.0;
        let px = |v: i32| (v as f32 * dpi).round() as i32;
        let c = design::colors(prefs);
        let mut st = DlgState {
            bg: CreateSolidBrush(rgb(c.base)),
            field_bg: CreateSolidBrush(rgb(c.field)),
            ink: c.ink,
            dim: c.dim,
            field: c.field,
            font: paint::font(px(14), 400, "Segoe UI"),
            edit_site: null_mut(),
            edit_user: null_mut(),
            edit_pass: null_mut(),
            btn_reveal: null_mut(),
            revealed: false,
            done: false,
            result: None,
        };
        let dw = px(420);
        let dh = px(310);
        let mut pr = RECT::default();
        GetWindowRect(parent, &mut pr);
        let x = pr.left + ((pr.right - pr.left) - dw) / 2;
        let y = pr.top + ((pr.bottom - pr.top) - dh) / 2;
        let title = if existing.is_some() {
            "Редактировать пароль"
        } else {
            "Добавить пароль"
        };
        let dlg = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            cls.as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dw,
            dh,
            parent,
            null_mut(),
            instance,
            &mut st as *mut DlgState as _,
        );
        if dlg.is_null() {
            DeleteObject(st.bg);
            DeleteObject(st.field_bg);
            DeleteObject(st.font);
            return None;
        }
        let dark = (!prefs.light) as i32;
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            dlg,
            20,
            &dark as *const _ as _,
            4,
        );

        let add_ctrl = |class: &str, text: &str, style: u32, ex: u32, cx: i32, cy: i32, cw: i32, ch: i32, id: usize| -> HWND {
            let hwnd = CreateWindowExW(
                ex,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                px(cx),
                px(cy),
                px(cw),
                px(ch),
                dlg,
                id as HMENU,
                instance,
                null(),
            );
            SendMessageW(hwnd, WM_SETFONT, st.font as usize, 1);
            hwnd
        };

        let site_init = existing
            .map(|e| e.origin.as_str())
            .or(default_origin)
            .unwrap_or("https://");
        let user_init = existing.map(|e| e.username.as_str()).unwrap_or("");
        let pass_init = existing.map(|e| e.password.as_str()).unwrap_or("");

        add_ctrl("STATIC", "Сайт (origin)", 0, 0, 20, 14, 360, 20, 0);
        st.edit_site = add_ctrl(
            "EDIT",
            site_init,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            0,
            20,
            36,
            364,
            26,
            ID_SITE,
        );
        add_ctrl("STATIC", "Логин или эл. почта", 0, 0, 20, 74, 360, 20, 0);
        st.edit_user = add_ctrl(
            "EDIT",
            user_init,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            0,
            20,
            96,
            364,
            26,
            ID_USER,
        );
        add_ctrl("STATIC", "Пароль", 0, 0, 20, 134, 360, 20, 0);
        st.edit_pass = add_ctrl(
            "EDIT",
            pass_init,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            0,
            20,
            156,
            264,
            26,
            ID_PASS,
        );
        SendMessageW(st.edit_pass, EM_SETPASSWORDCHAR, 0x25cf, 0);
        st.btn_reveal = add_ctrl(
            "BUTTON",
            "Показать",
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            292,
            156,
            92,
            26,
            ID_REVEAL,
        );
        add_ctrl(
            "BUTTON",
            "Сгенерировать",
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            20,
            196,
            130,
            28,
            ID_GEN,
        );
        add_ctrl(
            "BUTTON",
            "Сохранить",
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            0,
            188,
            234,
            96,
            30,
            1,
        );
        add_ctrl(
            "BUTTON",
            "Отмена",
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            292,
            234,
            92,
            30,
            2,
        );

        EnableWindow(parent, 0);
        SetFocus(if existing.is_some() {
            st.edit_user
        } else if default_origin.is_some() {
            st.edit_user
        } else {
            st.edit_site
        });

        let mut msg = MSG::default();
        while !st.done && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_QUIT {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if IsDialogMessageW(dlg, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        EnableWindow(parent, 1);
        SetActiveWindow(parent);
        DestroyWindow(dlg);
        DeleteObject(st.bg);
        DeleteObject(st.field_bg);
        DeleteObject(st.font);
        st.result
    }
}

impl Browser {
    pub fn has_password_offer(&self) -> bool {
        self.passwords
            .offer
            .as_ref()
            .is_some_and(|o| o.tab_id == self.current().id)
    }

    pub fn password_panel_rows(&self) -> Vec<PanelRow> {
        let mut rows = vec![PanelRow::AddButton, PanelRow::GenerateButton];
        let q = self.passwords.query.trim().to_lowercase();
        let cur_origin = origin_of(&self.site_tab().url).map(|(o, _)| o);

        let mut matches: Vec<&Credential> = Vec::new();
        let mut others: Vec<&Credential> = Vec::new();
        for e in &self.passwords.vault.entries {
            if !q.is_empty()
                && !e.host.to_lowercase().contains(&q)
                && !e.origin.to_lowercase().contains(&q)
                && !e.username.to_lowercase().contains(&q)
            {
                continue;
            }
            if cur_origin.as_deref() == Some(e.origin.as_str()) {
                matches.push(e);
            } else {
                others.push(e);
            }
        }
        matches.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.username.cmp(&b.username)));
        others.sort_by(|a, b| {
            a.host
                .cmp(&b.host)
                .then(a.username.cmp(&b.username))
                .then(b.updated.cmp(&a.updated))
        });

        if !matches.is_empty() {
            rows.push(PanelRow::Section("Для этого сайта"));
            for e in matches {
                rows.push(PanelRow::Entry {
                    id: e.id,
                    matching: true,
                });
            }
        }
        if !others.is_empty() {
            rows.push(PanelRow::Section("Сохранённые пароли"));
            for e in others {
                rows.push(PanelRow::Entry {
                    id: e.id,
                    matching: false,
                });
            }
        } else if rows.len() == 2 {
            rows.push(PanelRow::Section(if q.is_empty() {
                "Нет сохранённых паролей"
            } else {
                "Ничего не найдено"
            }));
        }

        rows.push(PanelRow::Section("Автозаполнение"));
        rows.push(PanelRow::TogglePasswords);
        rows.push(PanelRow::ToggleForms);
        rows.push(PanelRow::ClearPasswords);
        rows.push(PanelRow::ClearForms);
        rows.push(PanelRow::Section("Перенос данных"));
        rows.push(PanelRow::ImportCsv);
        rows.push(PanelRow::ExportCsv);

        let status = if self.passwords.pending.is_some() {
            "Идёт очистка…".into()
        } else if self.passwords.vault_error {
            "Ошибка чтения vault.dat".into()
        } else if self.passwords.unavailable {
            "Настройки WebView2 не применены".into()
        } else {
            format!(
                "Хранилище DPAPI · {} записей",
                self.passwords.vault.entries.len()
            )
        };
        rows.push(PanelRow::Status(status));
        rows
    }

    fn save_vault_checked(&mut self) {
        if save_vault(&path(), &self.passwords.vault).is_err() {
            self.passwords.vault_error = true;
            self.notify("Ошибка записи vault.dat");
        } else {
            self.passwords.vault_error = false;
        }
    }

    pub fn password_action(&mut self, action: u8) {
        match action {
            0 => {
                let default_origin = origin_of(&self.site_tab().url).map(|(o, _)| o);
                let Some((origin, host, user, pass)) =
                    prompt_entry(self.h, &self.prefs, None, default_origin.as_deref())
                else {
                    return;
                };
                let updated = upsert_credential(
                    &mut self.passwords.vault,
                    origin,
                    host,
                    user,
                    pass,
                    None,
                );
                self.save_vault_checked();
                self.notify(if updated {
                    "Пароль обновлён"
                } else {
                    "Пароль сохранён"
                });
            }
            1 => {
                let pwd = generate_password(18);
                if let Some(seq) = copy_to_clipboard(self.h, &pwd) {
                    self.passwords.clipboard_seq = Some(seq);
                    unsafe {
                        SetTimer(self.h, 7, 30_000, None);
                    }
                    self.notify("Пароль сгенерирован и скопирован");
                } else {
                    self.notify("Не удалось скопировать пароль");
                }
            }
            2 => {
                self.prefs.passwords = !self.prefs.passwords;
                if !self.prefs.passwords {
                    self.passwords.offer = None;
                    self.layout(false);
                }
                self.dirty = true;
                self.save();
            }
            3 => {
                let old_forms = self.prefs.forms;
                let next_forms = !old_forms;
                let views: Vec<&WebView> = self
                    .tabs
                    .iter()
                    .filter_map(|t| t.web.as_ref())
                    .chain(self.passwords.temporary.as_ref())
                    .collect();
                let mut failed = false;
                for v in &views {
                    if configure(v, false, next_forms).is_err() {
                        failed = true;
                        break;
                    }
                }
                if failed {
                    let mut rollback_err = false;
                    for v in &views {
                        if configure(v, false, old_forms).is_err() {
                            rollback_err = true;
                        }
                    }
                    self.passwords.unavailable = rollback_err;
                    self.notify("WebView2 отклонил настройку");
                    return;
                }
                self.passwords.unavailable = false;
                self.prefs.forms = next_forms;
                self.dirty = true;
                self.save();
            }
            4 | 5 => {
                if self.passwords.pending.is_some() {
                    return;
                }
                let kind = if action == 4 {
                    Kind::Passwords
                } else {
                    Kind::Forms
                };
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide(kind.question()).as_ptr(),
                        wide("Avello · Подтверждение удаления").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                } != IDYES
                {
                    return;
                }
                if kind == Kind::Passwords {
                    self.passwords.vault.entries.clear();
                    self.passwords.revealed = None;
                    self.passwords.offer = None;
                    self.save_vault_checked();
                    self.layout(false);
                }
                let result = if let Some(v) = self.tabs.iter().find_map(|t| t.web.as_ref()) {
                    clear(v, kind, self.h)
                } else {
                    let env = self.webview_env();
                    let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_additional_browser_args(WEB_ARGS)
                        .with_visible(false)
                        .with_browser_extensions_enabled(true)
                        .with_general_autofill_enabled(self.prefs.forms);
                    if let Some(env) = env {
                        builder = builder.with_environment(env);
                    }
                    let Ok(v) = builder.build_as_child(&Host(self.h)) else {
                        self.notify("Не удалось открыть профиль");
                        return;
                    };
                    let result = clear(&v, kind, self.h);
                    if result.is_ok() {
                        self.passwords.temporary = Some(v);
                    }
                    result
                };
                if result.is_ok() {
                    self.passwords.pending = Some(kind);
                } else {
                    self.notify("Не удалось запустить очистку");
                }
            }
            6 => {
                let Some(file) = transfer::pick_open_file(
                    self.h,
                    "Пароли CSV (*.csv)\0*.csv\0Все файлы (*.*)\0*.*\0\0",
                    "Импорт паролей из CSV",
                ) else {
                    return;
                };
                let text = match transfer::read_limited(&file) {
                    Ok(t) => t,
                    Err(msg) => {
                        self.notify(msg);
                        return;
                    }
                };
                let imported = match transfer::parse_passwords_csv(&text) {
                    Ok(rows) => rows,
                    Err(msg) => {
                        self.notify(msg);
                        return;
                    }
                };
                if imported.is_empty() {
                    self.notify("Подходящие записи не найдены");
                    return;
                }
                let mut added = 0usize;
                let mut updated = 0usize;
                for (origin, host, user, pass) in imported {
                    if upsert_credential(&mut self.passwords.vault, origin, host, user, pass, None) {
                        updated += 1;
                    } else {
                        added += 1;
                    }
                }
                self.passwords.revealed = None;
                self.save_vault_checked();
                self.layout(false);
                self.notify(&format!("Импорт: +{}, обн. {}", added, updated));
            }
            7 => {
                if self.passwords.vault.entries.is_empty() {
                    self.notify("Нет сохранённых паролей");
                    return;
                }
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide("Пароли будут сохранены в CSV-файл в открытом (незашифрованном) виде. Продолжить?").as_ptr(),
                        wide("Avello · Экспорт паролей").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                } != IDYES
                {
                    return;
                }
                let Some(dest) = transfer::pick_save_file(
                    self.h,
                    "Пароли CSV (*.csv)\0*.csv\0Все файлы (*.*)\0*.*\0\0",
                    "avello-passwords.csv",
                    "csv",
                    "Экспорт паролей в CSV",
                ) else {
                    return;
                };
                let csv = transfer::format_passwords_csv(&self.passwords.vault.entries);
                match fs::write(&dest, csv.as_bytes()) {
                    Ok(()) => self.notify(&format!(
                        "Экспортировано паролей: {}",
                        self.passwords.vault.entries.len()
                    )),
                    Err(_) => self.notify("Не удалось сохранить файл"),
                }
            }
            _ => {}
        }
    }

    pub fn password_entry_action(&mut self, id: u64, op: u8) {
        let Some(entry) = self.passwords.entry(id).cloned() else {
            return;
        };
        let matching = origin_of(&self.site_tab().url).is_some_and(|(o, _)| o == entry.origin);
        match op {
            0 => {
                if matching {
                    if let Some(view) = &self.site_tab().web {
                        if fill_tab(view, &entry.username, &entry.password) {
                            self.notify("Данные подставлены");
                        } else {
                            self.notify("Форма входа не найдена");
                        }
                        return;
                    }
                }
                self.password_entry_action(id, 3);
            }
            1 => {
                if let Some(seq) = copy_to_clipboard(self.h, &entry.password) {
                    self.passwords.clipboard_seq = Some(seq);
                    unsafe {
                        SetTimer(self.h, 7, 30_000, None);
                    }
                    self.notify("Пароль скопирован (очистка через 30 с)");
                } else {
                    self.notify("Не удалось скопировать пароль");
                }
            }
            2 => {
                self.passwords.revealed = if self.passwords.revealed == Some(id) {
                    None
                } else {
                    Some(id)
                };
            }
            3 => {
                let is_revealed = self.passwords.revealed == Some(id);
                let fill_act = if matching && self.site_tab().web.is_some() {
                    A::PasswordEntry(id, 0)
                } else {
                    A::None
                };
                let user_act = if entry.username.is_empty() {
                    A::None
                } else {
                    A::PasswordEntry(id, 4)
                };
                let picked = actions::choose(
                    self.h,
                    &[
                        ("Заполнить на странице", fill_act),
                        ("Копировать логин", user_act),
                        ("Копировать пароль", A::PasswordEntry(id, 1)),
                        (
                            if is_revealed {
                                "Скрыть пароль"
                            } else {
                                "Показать пароль"
                            },
                            A::PasswordEntry(id, 2),
                        ),
                        ("Редактировать…", A::PasswordEntry(id, 5)),
                        ("", A::None),
                        ("Удалить", A::PasswordEntry(id, 6)),
                    ],
                );
                self.act(picked);
            }
            4 => {
                if !entry.username.is_empty() {
                    if copy_to_clipboard(self.h, &entry.username).is_some() {
                        self.passwords.clipboard_seq = None;
                        self.notify("Логин скопирован");
                    }
                }
            }
            5 => {
                let Some((origin, host, user, pass)) =
                    prompt_entry(self.h, &self.prefs, Some(&entry), None)
                else {
                    return;
                };
                upsert_credential(
                    &mut self.passwords.vault,
                    origin,
                    host,
                    user,
                    pass,
                    Some(id),
                );
                self.save_vault_checked();
                self.notify("Запись обновлена");
            }
            6 => {
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide(&format!("Удалить пароль для {}?", entry.host)).as_ptr(),
                        wide("Avello · Подтверждение удаления").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                } == IDYES
                {
                    self.passwords.vault.entries.retain(|e| e.id != id);
                    if self.passwords.revealed == Some(id) {
                        self.passwords.revealed = None;
                    }
                    self.save_vault_checked();
                    self.notify("Пароль удалён");
                }
            }
            _ => {}
        }
    }

    pub fn password_offer_action(&mut self, save: bool) {
        let Some(offer) = self.passwords.offer.take() else {
            return;
        };
        if save {
            let updated = upsert_credential(
                &mut self.passwords.vault,
                offer.origin,
                offer.host,
                offer.username,
                offer.password,
                None,
            );
            self.save_vault_checked();
            self.notify(if updated {
                "Пароль обновлён"
            } else {
                "Пароль сохранён"
            });
        }
        self.layout(false);
    }

    pub fn handle_vault_message(&mut self, tab_id: u64, source: String, msg: PageMsg) {
        if self.profiles.guest || self.profiles.incognito {
            return;
        }
        let Some((origin, host)) = origin_of(&source) else {
            return;
        };
        match msg {
            PageMsg::Ready => {
                if !self.prefs.passwords {
                    return;
                }
                let matches: Vec<&Credential> = self
                    .passwords
                    .vault
                    .entries
                    .iter()
                    .filter(|e| e.origin == origin)
                    .collect();
                if matches.len() == 1
                    && self
                        .passwords
                        .autofilled
                        .get(&tab_id)
                        .map(String::as_str)
                        != Some(source.as_str())
                {
                    let cred = matches[0];
                    if let Some(view) = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .and_then(|t| t.web.as_ref())
                    {
                        if fill_tab(view, &cred.username, &cred.password) {
                            self.passwords.autofilled.insert(tab_id, source);
                        }
                    }
                }
            }
            PageMsg::Submit { username, password } => {
                if !self.prefs.passwords
                    || password.is_empty()
                    || password.len() > 512
                    || username.len() > 256
                {
                    return;
                }
                let existing = self
                    .passwords
                    .vault
                    .entries
                    .iter_mut()
                    .find(|e| e.origin == origin && e.username == username);
                if let Some(entry) = existing {
                    if entry.password == password {
                        entry.updated = now_unix();
                        self.save_vault_checked();
                        return;
                    }
                    self.passwords.offer = Some(Offer {
                        tab_id,
                        origin,
                        host,
                        username,
                        password,
                        update: true,
                    });
                } else {
                    self.passwords.offer = Some(Offer {
                        tab_id,
                        origin,
                        host,
                        username,
                        password,
                        update: false,
                    });
                }
                self.layout(false);
            }
        }
    }

    pub fn cleared(&mut self, kind: Kind, success: bool) {
        if self.passwords.pending != Some(kind) {
            return;
        }
        self.passwords.pending = None;
        self.passwords.temporary = None;
        self.notify(match (success, kind) {
            (false, _) => "Ошибка очистки WebView2",
            (true, Kind::Passwords) => "Сохранённые пароли удалены",
            (true, Kind::Forms) => "Данные форм удалены",
        })
    }
}

#[cfg(test)]
pub fn verify(view: &WebView, h: HWND, wait: impl Fn(Kind)) {
    for (p, f) in [(true, true), (false, true), (true, false), (false, false)] {
        configure(view, p, f).unwrap();
    }
    for kind in [Kind::Passwords, Kind::Forms] {
        clear(view, kind, h).unwrap();
        wait(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_profile() {
        let prefs: Prefs = serde_json::from_str(r#"{"restore":false}"#).unwrap();
        assert!(!prefs.restore && prefs.passwords && prefs.forms);
        let prefs = Prefs {
            passwords: false,
            forms: true,
            ..Default::default()
        };
        let saved = serde_json::to_value(prefs).unwrap();
        assert_eq!(saved["passwords"], false);
        assert_eq!(saved["forms"], true);
        assert_ne!(Kind::Passwords.mask(), Kind::Forms.mask());
    }

    #[test]
    fn dpapi_roundtrip() {
        let sample = br#"{"hello":"world","pass":"P@ss!123"}"#;
        let cipher = dpapi_protect(sample).unwrap();
        assert_ne!(cipher.as_slice(), sample);
        let plain = dpapi_unprotect(&cipher).unwrap();
        assert_eq!(plain.as_slice(), sample);
    }

    #[test]
    fn vault_crud_and_origin_matching() {
        let dir = std::env::temp_dir().join(format!("Avello-VaultTest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(
            origin_of("https://Example.COM:443/login?next=/"),
            Some(("https://example.com".into(), "example.com".into()))
        );
        assert_eq!(
            normalize_origin("localhost:8080/signin"),
            Some(("http://localhost:8080".into(), "localhost".into()))
        );
        assert!(origin_of("https://user:pass@example.com").is_none());
        assert!(origin_of("file:///c:/secret").is_none());

        let mut vault = VaultData::default();
        assert!(!upsert_credential(
            &mut vault,
            "https://example.com".into(),
            "example.com".into(),
            "alice".into(),
            "oldPass1!".into(),
            None
        ));
        assert!(upsert_credential(
            &mut vault,
            "https://example.com".into(),
            "example.com".into(),
            "alice".into(),
            "newPass2@".into(),
            None
        ));
        assert_eq!(vault.entries.len(), 1);
        assert_eq!(vault.entries[0].password, "newPass2@");

        save_vault(&dir, &vault).unwrap();
        let (loaded, err) = load_vault(&dir);
        assert!(!err);
        assert_eq!(loaded.entries, vault.entries);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn password_generator_strength() {
        let pwd = generate_password(18);
        assert_eq!(pwd.len(), 18);
        assert!(pwd.chars().any(|c| c.is_ascii_lowercase()));
        assert!(pwd.chars().any(|c| c.is_ascii_uppercase()));
        assert!(pwd.chars().any(|c| c.is_ascii_digit()));
        assert!(pwd.chars().any(|c| "!@#$%^&*-_+=?".contains(c)));
        assert_ne!(pwd, generate_password(18));
    }

    #[test]
    fn fill_script_escapes_special_chars() {
        let js = fill_script("user'\"\\@example.com", "p$`\n\\'\"123");
        assert!(js.contains("user'\\\"\\\\@example.com"));
        assert!(js.contains("p$`\\n\\\\'\\\"123"));
    }
}
