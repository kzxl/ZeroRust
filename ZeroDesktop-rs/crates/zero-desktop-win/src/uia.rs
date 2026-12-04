//! Dedicated MTA-thread COM `IUIAutomation` engine:
//! - Cached BFS control tree snapshot (`CacheRequest` for all 18 properties + patterns)
//! - Semantic UIA actions (`click`/`invoke`, `set_value`, `expand`, `collapse`, `toggle`, `select_item`, `set_range`, `scroll_into_view`)
//! - Table / DataGrid extraction with optional `auto_scroll` pagination
//! - Native `#32770` file dialog automation

use std::collections::{HashSet, VecDeque};
use std::sync::{mpsc, OnceLock};
use std::time::Duration;

use serde::Serialize;
use windows::core::BSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded,
    IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationGridPattern, IUIAutomationInvokePattern,
    IUIAutomationRangeValuePattern, IUIAutomationScrollItemPattern, IUIAutomationScrollPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationSelectionPattern, IUIAutomationTablePattern,
    IUIAutomationTogglePattern, IUIAutomationTreeWalker, IUIAutomationValuePattern,
    ScrollAmount_LargeIncrement, ScrollAmount_NoAmount, TreeScope_Element, TreeScope_Subtree,
    UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
    UIA_ClassNamePropertyId, UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_CustomControlTypeId, UIA_DataGridControlTypeId, UIA_DataItemControlTypeId,
    UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GridPatternId,
    UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_InvokePatternId,
    UIA_IsEnabledPropertyId, UIA_IsExpandCollapsePatternAvailablePropertyId,
    UIA_IsGridPatternAvailablePropertyId, UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsKeyboardFocusablePropertyId, UIA_IsOffscreenPropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId, UIA_IsScrollPatternAvailablePropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId, UIA_IsSelectionPatternAvailablePropertyId,
    UIA_IsTablePatternAvailablePropertyId, UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_NamePropertyId, UIA_RangeValuePatternId, UIA_ScrollItemPatternId, UIA_ScrollPatternId,
    UIA_SelectionItemPatternId, UIA_SelectionPatternId, UIA_TableControlTypeId, UIA_TablePatternId,
    UIA_TogglePatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_ValueValuePropertyId,
    UIA_CONTROLTYPE_ID, UIA_PROPERTY_ID,
};
use windows::Win32::UI::WindowsAndMessaging::{GetDlgCtrlID, GetParent, SendMessageW, WM_COMMAND};
use zero_input::Win32PhysicalInjector;

#[derive(Debug, Clone, Serialize)]
pub struct UiaNode {
    pub i: usize,
    pub role: String,
    pub name: String,
    pub aid: String,
    pub cls: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub val: Option<String>,
    pub rect: [i32; 4],
    pub cx: i32,
    pub cy: i32,
    pub enabled: bool,
    pub offscreen: bool,
    pub focusable: bool,
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableExtractResult {
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub row_count: usize,
    pub col_count: usize,
    pub truncated: bool,
    pub pages_scrolled: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDialogResult {
    pub executed: bool,
    pub action: String,
    pub dialog_hwnd: isize,
    pub file_path: String,
    pub confirmed: bool,
}

enum UiaReq {
    Snapshot {
        hwnd: isize,
        max_nodes: usize,
        query: String,
        only_interactive: bool,
        reply: mpsc::Sender<Vec<UiaNode>>,
    },
    SemanticAction {
        hwnd: isize,
        index: usize,
        action: String,
        text: Option<String>,
        reply: mpsc::Sender<Result<(), String>>,
    },
    ExtractTable {
        hwnd: isize,
        index: isize,
        max_rows: usize,
        max_cols: usize,
        auto_scroll: bool,
        max_pages: usize,
        reply: mpsc::Sender<TableExtractResult>,
    },
    FileDialog {
        hwnd: isize,
        file_path: String,
        confirm: bool,
        reply: mpsc::Sender<Result<FileDialogResult, String>>,
    },
}

static UIA_TX: OnceLock<mpsc::Sender<UiaReq>> = OnceLock::new();

fn worker_tx() -> &'static mpsc::Sender<UiaReq> {
    UIA_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<UiaReq>();
        let _ = std::thread::Builder::new()
            .name("zvision-uia-mta".into())
            .spawn(move || unsafe { run_uia_worker(rx) });
        tx
    })
}

/// Captures a cached UIA control tree snapshot for `hwnd`.
pub fn snapshot_window(
    hwnd: isize,
    max_nodes: usize,
    query: &str,
    only_interactive: bool,
) -> Vec<UiaNode> {
    let (rtx, rrx) = mpsc::channel();
    if worker_tx()
        .send(UiaReq::Snapshot {
            hwnd,
            max_nodes,
            query: query.to_string(),
            only_interactive,
            reply: rtx,
        })
        .is_err()
    {
        return Vec::new();
    }
    rrx.recv_timeout(Duration::from_secs(10)).unwrap_or_default()
}

/// Executes a semantic UIA pattern action on the cached node at `index`.
pub fn try_semantic_action(
    hwnd: isize,
    index: usize,
    action: &str,
    text: Option<&str>,
) -> Result<(), String> {
    let (rtx, rrx) = mpsc::channel();
    worker_tx()
        .send(UiaReq::SemanticAction {
            hwnd,
            index,
            action: action.to_string(),
            text: text.map(|s| s.to_string()),
            reply: rtx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    rrx.recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| Err("UIA semantic action timeout".into()))
}

/// Extracts structured headers and rows from a UIA Grid/Table/List control.
pub fn extract_table(
    hwnd: isize,
    index: isize,
    max_rows: usize,
    max_cols: usize,
    auto_scroll: bool,
    max_pages: usize,
) -> TableExtractResult {
    let (rtx, rrx) = mpsc::channel();
    if worker_tx()
        .send(UiaReq::ExtractTable {
            hwnd,
            index,
            max_rows,
            max_cols,
            auto_scroll,
            max_pages,
            reply: rtx,
        })
        .is_err()
    {
        return empty_table();
    }
    rrx.recv_timeout(Duration::from_secs(15))
        .unwrap_or_else(|_| empty_table())
}

/// Automates a native `#32770` Windows file dialog (Open/Save).
pub fn automate_file_dialog(
    hwnd: isize,
    file_path: &str,
    confirm: bool,
) -> Result<FileDialogResult, String> {
    if file_path.is_empty() {
        return Err("invalid_argument: file_path is required for file_dialog".into());
    }
    let (rtx, rrx) = mpsc::channel();
    worker_tx()
        .send(UiaReq::FileDialog {
            hwnd,
            file_path: file_path.to_string(),
            confirm,
            reply: rtx,
        })
        .map_err(|_| "UIA worker channel closed".to_string())?;
    rrx.recv_timeout(Duration::from_secs(10))
        .unwrap_or_else(|_| Err("UIA file_dialog timeout".into()))
}

/// Computes deterministic 64-bit FNV-1a tree hash matching `UiaTree.ComputeTreeHash`.
pub fn compute_tree_hash(nodes: &[UiaNode]) -> String {
    let mut h: u64 = 14_695_981_039_346_656_037;
    for n in nodes {
        fnv_add(&mut h, &n.role);
        fnv_add(&mut h, &n.name);
        fnv_add(&mut h, &n.aid);
        fnv_add(&mut h, n.val.as_deref().unwrap_or(""));
        fnv_add(&mut h, if n.enabled { "True" } else { "False" });
        for v in n.rect {
            fnv_add(&mut h, &v.to_string());
        }
    }
    format!("{h:016x}")
}

#[inline]
fn fnv_add(h: &mut u64, s: &str) {
    for &b in s.as_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(1_099_511_628_211);
    }
    *h ^= 0xFF;
    *h = h.wrapping_mul(1_099_511_628_211);
}

fn empty_table() -> TableExtractResult {
    TableExtractResult {
        found: false,
        control_type: None,
        name: None,
        headers: Vec::new(),
        rows: Vec::new(),
        row_count: 0,
        col_count: 0,
        truncated: false,
        pages_scrolled: 0,
    }
}

unsafe fn run_uia_worker(rx: mpsc::Receiver<UiaReq>) {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let uia: Option<IUIAutomation> = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
        .ok();
    let cache_req = uia
        .as_ref()
        .and_then(|u| build_cache_request(u, TreeScope_Element).ok());
    let cache_req_subtree = uia
        .as_ref()
        .and_then(|u| build_cache_request(u, TreeScope_Subtree).ok());
    let walker = uia.as_ref().and_then(|u| u.ControlViewWalker().ok());

    let mut last_hwnd: isize = 0;
    let mut last_elements: Vec<IUIAutomationElement> = Vec::new();

    while let Ok(req) = rx.recv() {
        let (Some(u), Some(cr), Some(w)) = (&uia, &cache_req, &walker) else {
            match req {
                UiaReq::Snapshot { reply, .. } => {
                    let _ = reply.send(Vec::new());
                }
                UiaReq::SemanticAction { reply, .. } => {
                    let _ = reply.send(Err("UIA COM initialization failed".into()));
                }
                UiaReq::ExtractTable { reply, .. } => {
                    let _ = reply.send(empty_table());
                }
                UiaReq::FileDialog { reply, .. } => {
                    let _ = reply.send(Err("UIA COM initialization failed".into()));
                }
            }
            continue;
        };

        match req {
            UiaReq::Snapshot {
                hwnd,
                max_nodes,
                query,
                only_interactive,
                reply,
            } => {
                let (nodes, captured) = do_snapshot(
                    u,
                    cache_req_subtree.as_ref(),
                    cr,
                    w,
                    hwnd,
                    max_nodes,
                    &query,
                    only_interactive,
                );
                last_hwnd = hwnd;
                last_elements = captured;
                let _ = reply.send(nodes);
            }
            UiaReq::SemanticAction {
                hwnd,
                index,
                action,
                text,
                reply,
            } => {
                let res = if last_hwnd != hwnd || index >= last_elements.len() {
                    Err("Cached UIA node index not available for this window".into())
                } else {
                    do_semantic_action(u, w, &last_elements[index], &action, text.as_deref())
                };
                let _ = reply.send(res);
            }
            UiaReq::ExtractTable {
                hwnd,
                index,
                max_rows,
                max_cols,
                auto_scroll,
                max_pages,
                reply,
            } => {
                let cached = if index >= 0 && last_hwnd == hwnd && (index as usize) < last_elements.len() {
                    Some(&last_elements[index as usize])
                } else {
                    None
                };
                let res = do_extract_table(u, w, hwnd, cached, max_rows, max_cols, auto_scroll, max_pages);
                let _ = reply.send(res);
            }
            UiaReq::FileDialog {
                hwnd,
                file_path,
                confirm,
                reply,
            } => {
                let res = do_file_dialog(u, w, hwnd, &file_path, confirm);
                let _ = reply.send(res);
            }
        }
    }
}

unsafe fn build_cache_request(
    uia: &IUIAutomation,
    scope: windows::Win32::UI::Accessibility::TreeScope,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    let req = uia.CreateCacheRequest()?;
    req.SetTreeScope(scope)?;
    if scope == TreeScope_Subtree {
        if let Ok(cond) = uia.ControlViewCondition() {
            let _ = req.SetTreeFilter(&cond);
        }
    }
    for prop in [
        UIA_ControlTypePropertyId,
        UIA_NamePropertyId,
        UIA_AutomationIdPropertyId,
        UIA_ClassNamePropertyId,
        UIA_IsEnabledPropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_IsKeyboardFocusablePropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_IsInvokePatternAvailablePropertyId,
        UIA_IsValuePatternAvailablePropertyId,
        UIA_IsTogglePatternAvailablePropertyId,
        UIA_IsSelectionItemPatternAvailablePropertyId,
        UIA_IsExpandCollapsePatternAvailablePropertyId,
        UIA_IsScrollPatternAvailablePropertyId,
        UIA_IsRangeValuePatternAvailablePropertyId,
        UIA_IsGridPatternAvailablePropertyId,
        UIA_IsTablePatternAvailablePropertyId,
        UIA_IsSelectionPatternAvailablePropertyId,
        UIA_ValueValuePropertyId,
    ] {
        let _ = req.AddProperty(prop);
    }
    Ok(req)
}

#[allow(clippy::too_many_arguments)]
unsafe fn do_snapshot(
    uia: &IUIAutomation,
    cr_subtree: Option<&IUIAutomationCacheRequest>,
    cr_elem: &IUIAutomationCacheRequest,
    walker: &IUIAutomationTreeWalker,
    hwnd: isize,
    max_nodes: usize,
    query: &str,
    only_interactive: bool,
) -> (Vec<UiaNode>, Vec<IUIAutomationElement>) {
    let mut result = Vec::new();
    let mut captured = Vec::new();
    if hwnd == 0 {
        return (result, captured);
    }
    let max_nodes = if max_nodes == 0 { 120 } else { max_nodes.min(300) };
    let q = query.trim();
    let q_opt = if q.is_empty() { None } else { Some(q.to_ascii_lowercase()) };
    let target_hwnd = HWND(hwnd as *mut core::ffi::c_void);

    let (root, use_cached_subtree) = if let Some(cr_sub) = cr_subtree {
        match uia.ElementFromHandleBuildCache(target_hwnd, cr_sub) {
            Ok(r) => (r, true),
            Err(_) => {
                let Ok(r) = uia.ElementFromHandleBuildCache(target_hwnd, cr_elem) else {
                    return (result, captured);
                };
                (r, false)
            }
        }
    } else {
        let Ok(r) = uia.ElementFromHandleBuildCache(target_hwnd, cr_elem) else {
            return (result, captured);
        };
        (r, false)
    };

    let mut queue: VecDeque<(IUIAutomationElement, usize)> = VecDeque::new();
    queue.push_back((root, 0));

    let max_visited = 1500usize;
    let mut visited = 0usize;

    while let Some((el, depth)) = queue.pop_front() {
        if result.len() >= max_nodes || visited >= max_visited {
            break;
        }
        visited += 1;

        let (role, name, aid, cls, enabled, offscreen, focusable, rect_opt, patterns, val) =
            read_element_info(&el, use_cached_subtree);

        let matches_query = match &q_opt {
            None => true,
            Some(ql) => {
                name.to_ascii_lowercase().contains(ql)
                    || aid.to_ascii_lowercase().contains(ql)
                    || val.to_ascii_lowercase().contains(ql)
                    || role.to_ascii_lowercase().contains(ql)
            }
        };

        let is_interactive = !patterns.is_empty() || focusable || is_interactive_role(&role);

        if let Some(rect) = rect_opt {
            if depth > 0 && (!only_interactive || is_interactive) && matches_query {
                let idx = captured.len();
                captured.push(el.clone());
                result.push(UiaNode {
                    i: idx,
                    role,
                    name: clip_str(&name, 140),
                    aid: clip_str(&aid, 80),
                    cls: clip_str(&cls, 60),
                    val: if val.is_empty() {
                        None
                    } else {
                        Some(clip_str(&val, 140))
                    },
                    rect,
                    cx: rect[0] + rect[2] / 2,
                    cy: rect[1] + rect[3] / 2,
                    enabled,
                    offscreen,
                    focusable,
                    patterns,
                });
            }
        }

        if depth < 14 {
            if use_cached_subtree {
                if let Ok(children) = el.GetCachedChildren() {
                    if let Ok(len) = children.Length() {
                        let cap = (len.max(0) as usize).min(180);
                        for idx in 0..cap {
                            if let Ok(child) = children.GetElement(idx as i32) {
                                queue.push_back((child, depth + 1));
                            }
                        }
                    }
                }
            } else if let Ok(mut child) = walker.GetFirstChildElementBuildCache(&el, cr_elem) {
                let mut guard = 0usize;
                while guard < 180 {
                    queue.push_back((child.clone(), depth + 1));
                    guard += 1;
                    match walker.GetNextSiblingElementBuildCache(&child, cr_elem) {
                        Ok(next) => child = next,
                        Err(_) => break,
                    }
                }
            }
        }
    }

    (result, captured)
}

#[allow(clippy::type_complexity)]
unsafe fn read_element_info(
    el: &IUIAutomationElement,
    cached_only: bool,
) -> (
    String,
    String,
    String,
    String,
    bool,
    bool,
    bool,
    Option<[i32; 4]>,
    Vec<String>,
    String,
) {
    let ct = if cached_only {
        el.CachedControlType().unwrap_or(UIA_CustomControlTypeId)
    } else {
        el.CachedControlType()
            .or_else(|_| el.CurrentControlType())
            .unwrap_or(UIA_CustomControlTypeId)
    };
    let role = map_control_type(ct);
    let name = if cached_only {
        el.CachedName().map(|s| safe_str(&s.to_string())).unwrap_or_default()
    } else {
        el.CachedName()
            .or_else(|_| el.CurrentName())
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default()
    };
    let aid = if cached_only {
        el.CachedAutomationId()
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default()
    } else {
        el.CachedAutomationId()
            .or_else(|_| el.CurrentAutomationId())
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default()
    };
    let cls = if cached_only {
        el.CachedClassName()
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default()
    } else {
        el.CachedClassName()
            .or_else(|_| el.CurrentClassName())
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default()
    };
    let enabled = if cached_only {
        el.CachedIsEnabled().map(|b| b.as_bool()).unwrap_or(true)
    } else {
        el.CachedIsEnabled()
            .or_else(|_| el.CurrentIsEnabled())
            .map(|b| b.as_bool())
            .unwrap_or(true)
    };
    let offscreen = if cached_only {
        el.CachedIsOffscreen().map(|b| b.as_bool()).unwrap_or(false)
    } else {
        el.CachedIsOffscreen()
            .or_else(|_| el.CurrentIsOffscreen())
            .map(|b| b.as_bool())
            .unwrap_or(false)
    };
    let focusable = if cached_only {
        el.CachedIsKeyboardFocusable()
            .map(|b| b.as_bool())
            .unwrap_or(false)
    } else {
        el.CachedIsKeyboardFocusable()
            .or_else(|_| el.CurrentIsKeyboardFocusable())
            .map(|b| b.as_bool())
            .unwrap_or(false)
    };

    let rect_avail = if cached_only {
        el.CachedBoundingRectangle().ok()
    } else {
        el.CachedBoundingRectangle()
            .or_else(|_| el.CurrentBoundingRectangle())
            .ok()
    };
    let rect_opt = rect_avail.and_then(|r| {
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w > 0 && h > 0 {
            Some([r.left, r.top, w, h])
        } else {
            None
        }
    });

    let mut patterns = Vec::new();
    for (prop, label) in [
        (UIA_IsInvokePatternAvailablePropertyId, "Invoke"),
        (UIA_IsValuePatternAvailablePropertyId, "Value"),
        (UIA_IsTogglePatternAvailablePropertyId, "Toggle"),
        (UIA_IsSelectionItemPatternAvailablePropertyId, "Select"),
        (UIA_IsExpandCollapsePatternAvailablePropertyId, "Expand"),
        (UIA_IsScrollPatternAvailablePropertyId, "Scroll"),
        (UIA_IsRangeValuePatternAvailablePropertyId, "Range"),
        (UIA_IsGridPatternAvailablePropertyId, "Grid"),
        (UIA_IsTablePatternAvailablePropertyId, "Table"),
        (UIA_IsSelectionPatternAvailablePropertyId, "Selection"),
    ] {
        if cached_bool_prop(el, prop) {
            patterns.push(label.to_string());
        }
    }

    let mut val = String::new();
    if patterns.iter().any(|p| p == "Value") {
        if let Ok(v) = el.GetCachedPropertyValueEx(UIA_ValueValuePropertyId, true) {
            val = variant_to_string(&v);
        }
        if !cached_only && val.is_empty() {
            if let Ok(pat) = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                if let Ok(bstr) = pat.CurrentValue() {
                    val = safe_str(&bstr.to_string());
                }
            }
        }
    }
    if !cached_only && val.is_empty() && patterns.iter().any(|p| p == "Selection") {
        if let Ok(sel_pat) = el.GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId) {
            if let Ok(arr) = sel_pat.GetCurrentSelection() {
                if let Ok(len) = arr.Length() {
                    if len > 0 {
                        if let Ok(first) = arr.GetElement(0) {
                            if let Ok(bstr) = first.CurrentName() {
                                val = safe_str(&bstr.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    (role, name, aid, cls, enabled, offscreen, focusable, rect_opt, patterns, val)
}

unsafe fn cached_bool_prop(el: &IUIAutomationElement, prop: UIA_PROPERTY_ID) -> bool {
    if let Ok(v) = el.GetCachedPropertyValueEx(prop, true) {
        if let Ok(b) = bool::try_from(&v) {
            return b;
        }
    }
    false
}

unsafe fn variant_to_string(v: &VARIANT) -> String {
    if v.Anonymous.Anonymous.vt == VT_BSTR {
        return safe_str(&v.Anonymous.Anonymous.Anonymous.bstrVal.to_string());
    }
    String::new()
}

const CB_FINDSTRING: u32 = 0x014C;
const CB_SETCURSEL: u32 = 0x014E;
const CB_SHOWDROPDOWN: u32 = 0x014F;
const CB_FINDSTRINGEXACT: u32 = 0x0158;
const CBN_SELCHANGE: usize = 1;

unsafe fn is_combobox_element(el: &IUIAutomationElement) -> bool {
    el.CurrentControlType().ok() == Some(UIA_ComboBoxControlTypeId)
}

unsafe fn native_hwnd_of(el: &IUIAutomationElement) -> Option<HWND> {
    let h = el.CurrentNativeWindowHandle().ok()?;
    if h.0.is_null() {
        None
    } else {
        Some(h)
    }
}

unsafe fn invoke_combobox_button(walker: &IUIAutomationTreeWalker, combo: &IUIAutomationElement) -> bool {
    if let Ok(mut c) = walker.GetFirstChildElement(combo) {
        let mut g = 0usize;
        while g < 16 {
            if c.CurrentControlType().ok() == Some(UIA_ButtonControlTypeId) {
                if let Ok(ip) = c.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    if ip.Invoke().is_ok() {
                        return true;
                    }
                }
            }
            g += 1;
            match walker.GetNextSiblingElement(&c) {
                Ok(n) => c = n,
                Err(_) => break,
            }
        }
    }
    false
}

unsafe fn find_item_in_desktop_combolbox(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    target: &str,
) -> Option<IUIAutomationElement> {
    let root = uia.GetRootElement().ok()?;
    let mut cur = walker.GetFirstChildElement(&root).ok()?;
    for _ in 0..60 {
        let cls = cur.CurrentClassName().map(|s| s.to_string()).unwrap_or_default();
        let ct = cur.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
        if cls == "ComboLBox" || ct == UIA_ListControlTypeId {
            if let Some(hit) = find_descendant_by_name(walker, &cur, target, 200) {
                return Some(hit);
            }
        }
        match walker.GetNextSiblingElement(&cur) {
            Ok(n) => cur = n,
            Err(_) => break,
        }
    }
    None
}

unsafe fn select_combobox_win32(cb_hwnd: HWND, target: &str) -> Result<(), String> {
    let mut wide: Vec<u16> = target.encode_utf16().collect();
    wide.push(0);
    let mut idx = SendMessageW(
        cb_hwnd,
        CB_FINDSTRINGEXACT,
        Some(WPARAM(usize::MAX)),
        Some(LPARAM(wide.as_ptr() as isize)),
    )
    .0;
    if idx < 0 {
        idx = SendMessageW(
            cb_hwnd,
            CB_FINDSTRING,
            Some(WPARAM(usize::MAX)),
            Some(LPARAM(wide.as_ptr() as isize)),
        )
        .0;
    }
    if idx < 0 {
        return Err(format!("Item not found in container: {target}"));
    }
    SendMessageW(cb_hwnd, CB_SETCURSEL, Some(WPARAM(idx as usize)), Some(LPARAM(0)));
    if let Ok(parent) = GetParent(cb_hwnd) {
        if !parent.0.is_null() {
            let ctrl_id = GetDlgCtrlID(cb_hwnd) as usize & 0xFFFF;
            let _ = SendMessageW(
                parent,
                WM_COMMAND,
                Some(WPARAM(ctrl_id | (CBN_SELCHANGE << 16))),
                Some(LPARAM(cb_hwnd.0 as isize)),
            );
        }
    }
    Ok(())
}

unsafe fn do_semantic_action(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    el: &IUIAutomationElement,
    action: &str,
    text: Option<&str>,
) -> Result<(), String> {
    match action {
        "focus" => el.SetFocus().map_err(|e| format!("SetFocus: {e}")),
        "invoke" | "click" => {
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                return p.Invoke().map_err(|e| format!("Invoke: {e}"));
            }
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
                return p.Toggle().map_err(|e| format!("Toggle: {e}"));
            }
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                return p.Select().map_err(|e| format!("Select: {e}"));
            }
            Err("Element lacks Invoke/Toggle/SelectionItem pattern".into())
        }
        "set_value" => {
            let p = el
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .map_err(|_| "Element lacks ValuePattern".to_string())?;
            let bstr = BSTR::from(text.unwrap_or(""));
            p.SetValue(&bstr).map_err(|e| format!("SetValue: {e}"))
        }
        "scroll_into_view" => {
            let p = el
                .GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
                .map_err(|_| "Element lacks ScrollItemPattern".to_string())?;
            p.ScrollIntoView().map_err(|e| format!("ScrollIntoView: {e}"))
        }
        "expand" => {
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
                return p.Expand().map_err(|e| format!("Expand: {e}"));
            }
            if is_combobox_element(el) {
                if let Some(cb_hwnd) = native_hwnd_of(el) {
                    SendMessageW(cb_hwnd, CB_SHOWDROPDOWN, Some(WPARAM(1)), Some(LPARAM(0)));
                    return Ok(());
                }
                if invoke_combobox_button(walker, el) {
                    return Ok(());
                }
            }
            Err("Element lacks ExpandCollapsePattern".to_string())
        }
        "collapse" => {
            if let Ok(p) = el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
                return p.Collapse().map_err(|e| format!("Collapse: {e}"));
            }
            if is_combobox_element(el) {
                if let Some(cb_hwnd) = native_hwnd_of(el) {
                    SendMessageW(cb_hwnd, CB_SHOWDROPDOWN, Some(WPARAM(0)), Some(LPARAM(0)));
                    return Ok(());
                }
            }
            Err("Element lacks ExpandCollapsePattern".to_string())
        }
        "toggle" => {
            let p = el
                .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                .map_err(|_| "Element lacks TogglePattern".to_string())?;
            p.Toggle().map_err(|e| format!("Toggle: {e}"))
        }
        "set_range" => {
            let p = el
                .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                .map_err(|_| "Element lacks RangeValuePattern".to_string())?;
            let raw = text.unwrap_or("").trim();
            let val: f64 = raw
                .parse()
                .map_err(|_| format!("Invalid numeric range value: {raw}"))?;
            let min = p.CurrentMinimum().unwrap_or(f64::MIN);
            let max = p.CurrentMaximum().unwrap_or(f64::MAX);
            p.SetValue(val.clamp(min, max))
                .map_err(|e| format!("RangeValue SetValue: {e}"))
        }
        "select_item" => {
            let target_txt = text.unwrap_or("").trim();
            if target_txt.is_empty() {
                let p = el
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .map_err(|_| "Element lacks SelectionItemPattern".to_string())?;
                return p.Select().map_err(|e| format!("Select: {e}"));
            }

            let is_combo = is_combobox_element(el);
            let cb_hwnd = if is_combo { native_hwnd_of(el) } else { None };
            if is_combo {
                if let Some(h) = cb_hwnd {
                    if select_combobox_win32(h, target_txt).is_ok() {
                        return Ok(());
                    }
                }
            }

            let mut expanded_here = false;
            let mut expanded_win32 = false;
            let exp_pat = el
                .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                .ok();
            if let Some(ref ep) = exp_pat {
                if ep.CurrentExpandCollapseState().ok() == Some(ExpandCollapseState_Collapsed) {
                    if ep.Expand().is_ok() {
                        expanded_here = true;
                        std::thread::sleep(Duration::from_millis(60));
                    }
                }
            } else if is_combo {
                if let Some(h) = cb_hwnd {
                    SendMessageW(h, CB_SHOWDROPDOWN, Some(WPARAM(1)), Some(LPARAM(0)));
                    expanded_win32 = true;
                    std::thread::sleep(Duration::from_millis(50));
                } else if invoke_combobox_button(walker, el) {
                    expanded_win32 = true;
                    std::thread::sleep(Duration::from_millis(50));
                }
            }

            let found = find_descendant_by_name(walker, el, target_txt, 200).or_else(|| {
                if is_combo {
                    find_item_in_desktop_combolbox(uia, walker, target_txt)
                } else {
                    None
                }
            });

            let mut selected = false;
            if let Some(ref item) = found {
                if let Ok(sp) = item.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
                    if sp.Select().is_ok() {
                        selected = true;
                    }
                }
                if !selected {
                    if let Ok(ip) = item.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                        if ip.Invoke().is_ok() {
                            selected = true;
                        }
                    }
                }
                if !selected && item.SetFocus().is_ok() {
                    selected = true;
                }
            }

            if expanded_here {
                if let Some(ref ep) = exp_pat {
                    if ep.CurrentExpandCollapseState().ok() == Some(ExpandCollapseState_Expanded) {
                        let _ = ep.Collapse();
                    }
                }
            } else if expanded_win32 {
                if let Some(h) = cb_hwnd {
                    SendMessageW(h, CB_SHOWDROPDOWN, Some(WPARAM(0)), Some(LPARAM(0)));
                }
            }

            if selected {
                Ok(())
            } else if found.is_some() {
                Err(format!("Found item lacks Select/Invoke pattern: {target_txt}"))
            } else {
                Err(format!("Item not found in container: {target_txt}"))
            }
        }
        _ => Err(format!("Unsupported semantic action: {action}")),
    }
}

unsafe fn find_descendant_by_name(
    walker: &IUIAutomationTreeWalker,
    root: &IUIAutomationElement,
    target: &str,
    max_visit: usize,
) -> Option<IUIAutomationElement> {
    let target_lower = target.to_ascii_lowercase();
    let mut q = VecDeque::new();
    if let Ok(mut c) = walker.GetFirstChildElement(root) {
        let mut g = 0usize;
        while g < 100 {
            q.push_back(c.clone());
            g += 1;
            match walker.GetNextSiblingElement(&c) {
                Ok(n) => c = n,
                Err(_) => break,
            }
        }
    }

    let mut partial = None;
    let mut visited = 0usize;
    while let Some(cur) = q.pop_front() {
        if visited >= max_visit {
            break;
        }
        visited += 1;
        let name = cur.CurrentName().map(|s| s.to_string()).unwrap_or_default();
        if name.trim().eq_ignore_ascii_case(target) {
            return Some(cur);
        }
        if partial.is_none() && name.to_ascii_lowercase().contains(&target_lower) {
            partial = Some(cur.clone());
        }
        if let Ok(mut c) = walker.GetFirstChildElement(&cur) {
            let mut g = 0usize;
            while g < 100 {
                q.push_back(c.clone());
                g += 1;
                match walker.GetNextSiblingElement(&c) {
                    Ok(n) => c = n,
                    Err(_) => break,
                }
            }
        }
    }
    partial
}

unsafe fn do_extract_table(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    hwnd: isize,
    cached_target: Option<&IUIAutomationElement>,
    max_rows: usize,
    max_cols: usize,
    auto_scroll: bool,
    max_pages: usize,
) -> TableExtractResult {
    if hwnd == 0 {
        return empty_table();
    }
    let max_rows = if max_rows == 0 { 100 } else { max_rows.min(500) };
    let max_cols = if max_cols == 0 { 32 } else { max_cols.min(64) };
    let page_cap = if max_pages == 0 { 10 } else { max_pages.clamp(1, 25) };

    let found_target = if let Some(t) = cached_target {
        Some(t.clone())
    } else if let Ok(root) = uia.ElementFromHandle(HWND(hwnd as *mut core::ffi::c_void)) {
        let mut q = VecDeque::new();
        q.push_back(root.clone());
        let mut visited = 0usize;
        let mut hit = None;
        while let Some(cur) = q.pop_front() {
            if visited >= 600 {
                break;
            }
            visited += 1;
            if visited > 1 {
                let ct = cur.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
                if cur.GetCurrentPatternAs::<IUIAutomationTablePattern>(UIA_TablePatternId).is_ok()
                    || cur.GetCurrentPatternAs::<IUIAutomationGridPattern>(UIA_GridPatternId).is_ok()
                    || ct == UIA_TableControlTypeId
                    || ct == UIA_DataGridControlTypeId
                    || ct == UIA_ListControlTypeId
                {
                    hit = Some(cur);
                    break;
                }
            }
            if let Ok(mut c) = walker.GetFirstChildElement(&cur) {
                let mut g = 0usize;
                while g < 120 {
                    q.push_back(c.clone());
                    g += 1;
                    match walker.GetNextSiblingElement(&c) {
                        Ok(n) => c = n,
                        Err(_) => break,
                    }
                }
            }
        }
        hit
    } else {
        None
    };

    let Some(target) = found_target else {
        return empty_table();
    };

    let headers = extract_table_headers(walker, &target, max_cols);
    let mut col_count = headers.len();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut truncated = false;
    let mut pages_scrolled = 0usize;

    if !auto_scroll {
        let (r, pc, trunc) = read_visible_table_rows(walker, &target, max_rows, max_cols, headers.len());
        rows = r;
        if pc > col_count {
            col_count = pc;
        }
        truncated = trunc;
    } else {
        let mut seen = HashSet::new();
        let scroll_pat = target
            .GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
            .ok();

        for _ in 0..page_cap {
            if rows.len() >= max_rows {
                break;
            }
            let (page_rows, pc, page_trunc) =
                read_visible_table_rows(walker, &target, max_rows, max_cols, headers.len());
            if pc > col_count {
                col_count = pc;
            }
            let mut added = 0usize;
            for r in page_rows {
                let key = r.join("\u{001f}");
                if seen.insert(key) {
                    if rows.len() >= max_rows {
                        truncated = true;
                        break;
                    }
                    rows.push(r);
                    added += 1;
                }
            }
            if page_trunc {
                truncated = true;
            }
            if rows.len() >= max_rows || added == 0 {
                break;
            }
            let Some(ref sp) = scroll_pat else { break };
            let can_scroll = sp
                .CurrentVerticallyScrollable()
                .map(|b| b.as_bool())
                .unwrap_or(false)
                && sp
                    .CurrentVerticalScrollPercent()
                    .map(|p| (0.0..99.5).contains(&p))
                    .unwrap_or(false);
            if !can_scroll {
                break;
            }
            if sp
                .Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement)
                .is_err()
            {
                break;
            }
            pages_scrolled += 1;
            std::thread::sleep(Duration::from_millis(65));
        }
    }

    let ct_name = target
        .CurrentControlType()
        .map(map_control_type)
        .unwrap_or_else(|_| "Unknown".to_string());
    let name = target
        .CurrentName()
        .map(|s| safe_str(&s.to_string()))
        .unwrap_or_default();

    TableExtractResult {
        found: true,
        control_type: Some(ct_name),
        name: Some(name),
        headers,
        row_count: rows.len(),
        rows,
        col_count,
        truncated,
        pages_scrolled,
    }
}

unsafe fn extract_table_headers(
    walker: &IUIAutomationTreeWalker,
    target: &IUIAutomationElement,
    max_cols: usize,
) -> Vec<String> {
    let mut headers = Vec::new();
    if let Ok(tp) = target.GetCurrentPatternAs::<IUIAutomationTablePattern>(UIA_TablePatternId) {
        if let Ok(arr) = tp.GetCurrentColumnHeaders() {
            if let Ok(len) = arr.Length() {
                for i in 0..len.min(max_cols as i32) {
                    if let Ok(el) = arr.GetElement(i) {
                        headers.push(
                            el.CurrentName()
                                .map(|s| safe_str(&s.to_string()))
                                .unwrap_or_default(),
                        );
                    }
                }
            }
        }
    }
    if headers.is_empty() {
        if let Ok(mut child) = walker.GetFirstChildElement(target) {
            while headers.len() < max_cols {
                let ct = child.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
                let cname = child
                    .CurrentName()
                    .map(|s| safe_str(&s.to_string()))
                    .unwrap_or_default();
                if ct == UIA_HeaderControlTypeId
                    || (ct == UIA_CustomControlTypeId && cname.eq_ignore_ascii_case("Top Row"))
                {
                    if let Ok(mut hc) = walker.GetFirstChildElement(&child) {
                        while headers.len() < max_cols {
                            let hname = hc
                                .CurrentName()
                                .map(|s| safe_str(&s.to_string()))
                                .unwrap_or_default();
                            if !hname.eq_ignore_ascii_case("Top Left Header Cell") {
                                headers.push(hname);
                            }
                            match walker.GetNextSiblingElement(&hc) {
                                Ok(n) => hc = n,
                                Err(_) => break,
                            }
                        }
                    }
                    if !headers.is_empty() {
                        break;
                    }
                }
                match walker.GetNextSiblingElement(&child) {
                    Ok(n) => child = n,
                    Err(_) => break,
                }
            }
        }
    }
    headers
}

unsafe fn read_visible_table_rows(
    walker: &IUIAutomationTreeWalker,
    target: &IUIAutomationElement,
    max_rows: usize,
    max_cols: usize,
    header_count: usize,
) -> (Vec<Vec<String>>, usize, bool) {
    let mut rows = Vec::new();
    let mut col_count = header_count;
    let mut truncated = false;

    if let Ok(grid) = target.GetCurrentPatternAs::<IUIAutomationGridPattern>(UIA_GridPatternId) {
        let total_rows = grid.CurrentRowCount().unwrap_or(0).max(0) as usize;
        let total_cols = grid.CurrentColumnCount().unwrap_or(0).max(0) as usize;
        if total_rows > max_rows || total_cols > max_cols {
            truncated = true;
        }
        let r_limit = total_rows.min(max_rows);
        let c_limit = total_cols.min(max_cols);
        col_count = col_count.max(c_limit);

        for r in 0..r_limit {
            let mut row_cells = Vec::with_capacity(c_limit);
            for c in 0..c_limit {
                let mut cell_text = String::new();
                if let Ok(item) = grid.GetItem(r as i32, c as i32) {
                    if let Ok(vp) = item.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                        if let Ok(bstr) = vp.CurrentValue() {
                            cell_text = safe_str(&bstr.to_string());
                        }
                    }
                    if cell_text.is_empty() {
                        cell_text = item
                            .CurrentName()
                            .map(|s| safe_str(&s.to_string()))
                            .unwrap_or_default();
                    }
                }
                row_cells.push(cell_text);
            }
            rows.push(row_cells);
        }
    } else if let Ok(mut child) = walker.GetFirstChildElement(target) {
        loop {
            let ct = child.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
            let rname = child
                .CurrentName()
                .map(|s| safe_str(&s.to_string()))
                .unwrap_or_default();
            let is_row = ct == UIA_DataItemControlTypeId
                || ct == UIA_ListItemControlTypeId
                || ct == UIA_TreeItemControlTypeId
                || (ct == UIA_CustomControlTypeId && rname.to_ascii_lowercase().starts_with("row"));
            if is_row {
                if rows.len() >= max_rows {
                    truncated = true;
                    break;
                }
                let mut row_cells = Vec::new();
                if let Ok(mut cell) = walker.GetFirstChildElement(&child) {
                    while row_cells.len() < max_cols {
                        let cell_ct = cell.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
                        if cell_ct != UIA_HeaderControlTypeId && cell_ct != UIA_HeaderItemControlTypeId {
                            let mut val = String::new();
                            if let Ok(vp) = cell.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                                if let Ok(bstr) = vp.CurrentValue() {
                                    val = safe_str(&bstr.to_string());
                                }
                            }
                            if val.is_empty() {
                                val = cell
                                    .CurrentName()
                                    .map(|s| safe_str(&s.to_string()))
                                    .unwrap_or_default();
                            }
                            row_cells.push(val);
                        }
                        match walker.GetNextSiblingElement(&cell) {
                            Ok(n) => cell = n,
                            Err(_) => break,
                        }
                    }
                }
                if row_cells.is_empty() {
                    row_cells.push(rname);
                }
                col_count = col_count.max(row_cells.len());
                rows.push(row_cells);
            }
            match walker.GetNextSiblingElement(&child) {
                Ok(n) => child = n,
                Err(_) => break,
            }
        }
    }

    (rows, col_count, truncated)
}

unsafe fn do_file_dialog(
    uia: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    hwnd: isize,
    file_path: &str,
    confirm: bool,
) -> Result<FileDialogResult, String> {
    let mut dialog: Option<IUIAutomationElement> = None;
    if hwnd != 0 {
        if let Ok(el) = uia.ElementFromHandle(HWND(hwnd as *mut core::ffi::c_void)) {
            if el.CurrentClassName().map(|s| s.to_string()).unwrap_or_default() == "#32770" {
                dialog = Some(el);
            }
        }
    }
    if dialog.is_none() {
        if let Ok(root) = uia.GetRootElement() {
            if let Ok(mut child) = walker.GetFirstChildElement(&root) {
                let mut g = 0usize;
                while g < 120 {
                    let cls = child.CurrentClassName().map(|s| s.to_string()).unwrap_or_default();
                    let off = child.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(true);
                    if cls == "#32770" && !off {
                        dialog = Some(child);
                        break;
                    }
                    g += 1;
                    match walker.GetNextSiblingElement(&child) {
                        Ok(n) => child = n,
                        Err(_) => break,
                    }
                }
            }
        }
    }
    let Some(dialog) = dialog else {
        return Err("dialog_not_found: No active Windows #32770 file dialog found".into());
    };

    let mut path_edit: Option<IUIAutomationElement> = None;
    let mut confirm_btn: Option<IUIAutomationElement> = None;
    let mut q = VecDeque::new();
    q.push_back(dialog.clone());
    let mut visited = 0usize;

    while let Some(cur) = q.pop_front() {
        if visited >= 400 {
            break;
        }
        visited += 1;
        let ct = cur.CurrentControlType().unwrap_or(UIA_CustomControlTypeId);
        let aid = cur.CurrentAutomationId().map(|s| s.to_string()).unwrap_or_default();
        let name = cur
            .CurrentName()
            .map(|s| safe_str(&s.to_string()))
            .unwrap_or_default();
        let name_lower = name.to_ascii_lowercase();

        if ct == UIA_EditControlTypeId
            && (aid == "1148" || name_lower.contains("file name") || name_lower.contains("tên tệp"))
            && (aid == "1148" || path_edit.is_none())
        {
            path_edit = Some(cur.clone());
        } else if ct == UIA_ButtonControlTypeId
            && (aid == "1"
                || name.eq_ignore_ascii_case("Open")
                || name.eq_ignore_ascii_case("Save")
                || name.eq_ignore_ascii_case("Mở")
                || name.eq_ignore_ascii_case("Lưu"))
            && (aid == "1" || confirm_btn.is_none())
        {
            confirm_btn = Some(cur.clone());
        }

        if let Ok(mut c) = walker.GetFirstChildElement(&cur) {
            let mut cg = 0usize;
            while cg < 80 {
                q.push_back(c.clone());
                cg += 1;
                match walker.GetNextSiblingElement(&c) {
                    Ok(n) => c = n,
                    Err(_) => break,
                }
            }
        }
    }

    let Some(edit_el) = path_edit else {
        return Err("dialog_control_missing: File name Edit box not found in dialog".into());
    };

    let mut set_ok = false;
    if let Ok(vp) = edit_el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
        if vp.SetValue(&BSTR::from(file_path)).is_ok() {
            set_ok = true;
        }
    }
    if !set_ok {
        let _ = edit_el.SetFocus();
        std::thread::sleep(Duration::from_millis(30));
        let injector = Win32PhysicalInjector::new();
        injector
            .clear_and_type(file_path)
            .map_err(|e| format!("file_dialog type failed: {e}"))?;
    }

    if confirm {
        std::thread::sleep(Duration::from_millis(40));
        let mut invoked = false;
        if let Some(btn) = confirm_btn {
            if let Ok(ip) = btn.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                if ip.Invoke().is_ok() {
                    invoked = true;
                }
            }
        }
        if !invoked {
            let _ = edit_el.SetFocus();
            std::thread::sleep(Duration::from_millis(20));
            let injector = Win32PhysicalInjector::new();
            let _ = injector.press_chord("enter");
        }
    }

    let dlg_hwnd = dialog
        .CurrentNativeWindowHandle()
        .map(|h| h.0 as isize)
        .unwrap_or(hwnd);

    Ok(FileDialogResult {
        executed: true,
        action: "file_dialog".to_string(),
        dialog_hwnd: dlg_hwnd,
        file_path: file_path.to_string(),
        confirmed: confirm,
    })
}

fn map_control_type(ct: UIA_CONTROLTYPE_ID) -> String {
    match ct.0 {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        _ => "Custom",
    }
    .to_string()
}

fn is_interactive_role(role: &str) -> bool {
    matches!(
        role,
        "Button"
            | "Edit"
            | "CheckBox"
            | "RadioButton"
            | "ComboBox"
            | "MenuItem"
            | "TabItem"
            | "ListItem"
            | "TreeItem"
            | "Hyperlink"
            | "Slider"
            | "DataItem"
    )
}

fn safe_str(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

fn clip_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}
